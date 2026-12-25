//! Card: a framed group of content with media, a header, a body and a footer, an optional
//! whole-card action, collapse and adaptive presentations (`specs/CARD.md`).

use egui::{
    CursorIcon, Id, IdSalt, Margin, Rect, Response, Role, Sense, Stroke, Ui, UiBuilder, Vec2,
    WidgetInfo, pos2, vec2,
};
use rusty_theme::{Size, Theme, Weight};

use crate::common::memory;
use crate::{
    Button, Glyph, SkeletonText, Variant,
    choice::{CheckMark, paint_checkbox_mark},
    common::{focus_visible, paint_focus_halo, setters},
    heading::{next_level, with_section_level},
};

/// A card's surface (`data-variant`, RC-CARD-2.1).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum CardVariant {
    /// Content on the page, on the raised surface. The default.
    #[default]
    Default,
    /// A chrome region, on the muted surface.
    Panel,
}

/// A card's interior padding (`data-density`, RC-CARD-2.2).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum CardDensity {
    /// The header, body and footer keep their own insets. The default.
    #[default]
    Default,
    /// One 10 px interior.
    Comfortable,
    /// One 8 px interior.
    Compact,
    /// One 4 × 6 px interior.
    Tight,
}

/// What an adaptive card shows (`data-presentation`, RC-CARD-7).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Presentation {
    /// Every region.
    #[default]
    Full,
    /// One header line; description, metadata and actions behind More.
    Compact,
    /// The leading content and the title (or its abbreviation); the rest behind More.
    Minimal,
}

/// How far past a breakpoint a card grows before it takes the larger presentation, in points.
const BAND: f32 = 8.0;

/// A presentation breakpoint: the card takes the presentation below either size.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PresentationStep {
    /// Below this width, in points.
    pub width: Option<f32>,
    /// Below this height, in points.
    pub height: Option<f32>,
}

impl PresentationStep {
    /// A breakpoint at `width`.
    pub fn width(width: f32) -> Self {
        Self {
            width: Some(width),
            height: None,
        }
    }
}

/// The smaller of what a card's two sides call for.
fn smaller(called_for: [Presentation; 2]) -> Presentation {
    [Presentation::Minimal, Presentation::Compact]
        .into_iter()
        .find(|presentation| called_for.contains(presentation))
        .unwrap_or_default()
}

/// The breakpoints of an adaptive card (`presentationSteps`); the library has no defaults.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PresentationSteps {
    /// Below it, the compact presentation.
    pub compact: Option<PresentationStep>,
    /// Below it, the minimal presentation.
    pub minimal: Option<PresentationStep>,
}

impl PresentationSteps {
    /// What each side of `size` calls for, the width and the height, after what it called for
    /// `last`: a side leaves a smaller presentation only [`BAND`] past its breakpoint, so a size
    /// that settles near one never swings between two (RC-CARD-7.1).
    fn called_for(self, size: Vec2, last: [Presentation; 2]) -> [Presentation; 2] {
        let step_of = |size: f32, limit: fn(PresentationStep) -> Option<f32>, last| {
            let below = |step: Option<PresentationStep>, held: bool| {
                let band = if held { BAND } else { 0.0 };
                (step.and_then(limit)).is_some_and(|limit| size < limit + band)
            };
            if below(self.minimal, last == Presentation::Minimal) {
                Presentation::Minimal
            } else if below(self.compact, last != Presentation::Full) {
                Presentation::Compact
            } else {
                Presentation::Full
            }
        };
        let [wide, tall] = last;
        [
            step_of(size.x, |step| step.width, wide),
            step_of(size.y, |step| step.height, tall),
        ]
    }
}

/// The selection a [`crate::CardGrid`] hands the card of one item, drawn first in its header row
/// (RC-CARD-5.3).
#[derive(Clone, Debug)]
pub struct CardSelection {
    pub(crate) id: Id,
    pub(crate) selected: bool,
    pub(crate) enabled: bool,
}

/// What a card reported this frame.
#[derive(Debug)]
pub struct CardResponse<R> {
    /// The whole card.
    pub response: Response,
    /// What the body closure returned, unless the card was collapsed or loading.
    pub inner: Option<R>,
    /// The card's action ran: its title, or a press elsewhere on the card (RC-CARD-3).
    pub activated: bool,
    /// The toggle asked for this expanded state (`onExpandedChange`, RC-CARD-6.2).
    pub expand_requested: Option<bool>,
    /// Whether the media, body and footer show.
    pub expanded: bool,
    /// The presentation the card drew.
    pub presentation: Presentation,
}

impl Default for CardMemory {
    fn default() -> Self {
        Self {
            rect: Rect::NOTHING,
            expanded: None,
            more_open: false,
            closed_height: 0.0,
            called_for: [Presentation::Full; 2],
        }
    }
}

/// What a card remembers between frames.
#[derive(Clone, Copy, Debug)]
struct CardMemory {
    rect: Rect,
    expanded: Option<bool>,
    more_open: bool,
    /// The height with More closed, which the presentation goes by: what More shows never changes
    /// it (RC-CARD-7.1).
    closed_height: f32,
    /// What the width and the height called for in the last pass.
    called_for: [Presentation; 2],
}

type Part<'a> = Box<dyn FnOnce(&mut Ui) + 'a>;

/// A framed container for a self-contained group of content (RC-CARD-1).
#[must_use = "show it with `card.show(ui, |ui| ..)`"]
pub struct Card<'a> {
    id_salt: IdSalt,
    title: String,
    description: String,
    meta: String,
    abbreviation: String,
    heading_level: Option<u8>,
    variant: CardVariant,
    density: CardDensity,
    small: bool,
    selected: bool,
    interactive: bool,
    flush: bool,
    fill: bool,
    url: Option<String>,
    action: bool,
    loading: bool,
    collapsible: bool,
    expanded: Option<bool>,
    default_expanded: bool,
    steps: PresentationSteps,
    selection: Option<CardSelection>,
    media: Option<Part<'a>>,
    leading: Option<Part<'a>>,
    actions: Option<Part<'a>>,
    summary: Option<Part<'a>>,
    footer: Option<Part<'a>>,
}

impl<'a> Card<'a> {
    /// A card keyed by `id_salt`, unique among its siblings.
    pub fn new(id_salt: impl std::hash::Hash + std::fmt::Debug) -> Self {
        Self {
            id_salt: IdSalt::new(id_salt),
            title: String::new(),
            description: String::new(),
            meta: String::new(),
            abbreviation: String::new(),
            heading_level: None,
            variant: CardVariant::Default,
            density: CardDensity::Default,
            small: false,
            selected: false,
            interactive: false,
            flush: false,
            fill: false,
            url: None,
            action: false,
            loading: false,
            collapsible: false,
            expanded: None,
            default_expanded: true,
            steps: PresentationSteps::default(),
            selection: None,
            media: None,
            leading: None,
            actions: None,
            summary: None,
            footer: None,
        }
    }

    setters! {
        /// The title, a heading that names the card (RC-CARD-1.2, RC-CARD-1.3).
        title(title: impl Into<String>) = title.into();
        /// Supporting text under the title.
        description(description: impl Into<String>) = description.into();
        /// Metadata after the description, such as an owner or a date (RC-CARD-6.1).
        meta(meta: impl Into<String>) = meta.into();
        /// The minimal presentation's short title (RC-CARD-7.2).
        abbreviation(abbreviation: impl Into<String>) = abbreviation.into();
    }

    /// The title's heading level, 1 to 6; one below the enclosing section's by default.
    pub fn heading_level(mut self, level: u8) -> Self {
        self.heading_level = Some(level.clamp(1, 6));
        self
    }

    setters! {
        /// The surface (RC-CARD-2.1).
        variant(variant: CardVariant) = variant;
        /// The interior padding (RC-CARD-2.2).
        density(density: CardDensity) = density;
    }

    /// `Sm` draws smaller insets and title; `Md` is the default (RC-CARD-2.6).
    pub fn size(mut self, size: Size) -> Self {
        self.small = matches!(size, Size::Xs | Size::Sm);
        self
    }

    setters! {
        /// Draws a selection edge for the current card (RC-CARD-2.3).
        selected(selected: bool) = selected;
        /// A hover affordance for a card that answers to a pointer (RC-CARD-2.4).
        interactive(interactive: bool) = interactive;
        /// Square corners and no side borders, set into a surrounding frame.
        flush(flush: bool) = flush;
        /// The body grows to the card's height and owns its interior.
        fill(fill: bool) = fill;
        /// Makes the title a link to `url`, and the card a press target (RC-CARD-3.1).
        url(url: impl Into<String>) = Some(url.into());
    }

    /// Makes the title a button, and the card a press target, reported as
    /// [`CardResponse::activated`] (RC-CARD-3.1).
    pub fn action(mut self) -> Self {
        self.action = true;
        self
    }

    setters! {
        /// Replaces the body with placeholder lines and marks the card busy (RC-CARD-4.2).
        loading(loading: bool) = loading;
        /// Draws an expand and collapse control that shows and hides the media, body and footer
        /// (RC-CARD-6.2).
        collapsible(collapsible: bool) = collapsible;
        /// Controls the expanded state: the card follows this value only, and reports requests in
        /// [`CardResponse::expand_requested`].
        expanded(expanded: bool) = Some(expanded);
        /// The expanded state a card that holds its own starts with; `true` by default.
        default_expanded(expanded: bool) = expanded;
        /// Breakpoints for the compact and minimal presentations (RC-CARD-7.1).
        presentation_steps(steps: PresentationSteps) => steps = steps;
        /// The selection checkbox a card grid hands its item's card (RC-CARD-5.3).
        grid_selection(selection: CardSelection) => selection = Some(selection);
        /// A cover drawn edge to edge before the header (RC-CARD-4.1).
        media(media: impl FnOnce(&mut Ui) + 'a) = Some(Box::new(media));
        /// Content before the title block, such as a status badge (RC-CARD-6.1).
        leading(leading: impl FnOnce(&mut Ui) + 'a) = Some(Box::new(leading));
        /// Header controls, on a line of their own after the header row (RC-CARD-6.3).
        actions(actions: impl FnOnce(&mut Ui) + 'a) = Some(Box::new(actions));
        /// The preview a collapsed card shows after its header (RC-CARD-6.1).
        summary(summary: impl FnOnce(&mut Ui) + 'a) = Some(Box::new(summary));
        /// The footer, muted and small.
        footer(footer: impl FnOnce(&mut Ui) + 'a) = Some(Box::new(footer));
    }

    fn has_action(&self) -> bool {
        self.url.is_some() || self.action
    }

    /// The card's interior padding and the gap between its parts, with a non-default density.
    fn interior(&self) -> Option<(Margin, f32)> {
        match self.density {
            CardDensity::Default => None,
            // .ui-card:not([data-density='default']) { gap: 8px; padding: 10px }
            CardDensity::Comfortable => Some((Margin::same(10), 8.0)),
            // [data-density='compact'] { padding: 8px }
            CardDensity::Compact => Some((Margin::same(8), 8.0)),
            // [data-density='tight'] { gap: 4px; padding: 4px 6px }
            CardDensity::Tight => Some((Margin::symmetric(6, 4), 4.0)),
        }
    }

    /// A part's own inset with the default density: header and body, then footer.
    fn insets(&self) -> (Margin, Margin) {
        if self.small {
            // [data-size='sm'] header, body { padding: 8px 12px } footer { padding: 6px 12px }
            (Margin::symmetric(12, 8), Margin::symmetric(12, 6))
        } else {
            // .ui-card__header, .ui-card__body { padding: 12px 16px } .ui-card__footer { 8px 16px }
            (Margin::symmetric(16, 12), Margin::symmetric(16, 8))
        }
    }

    /// Shows the card; `body` draws its content.
    pub fn show<R>(self, ui: &mut Ui, body: impl FnOnce(&mut Ui) -> R) -> CardResponse<R> {
        let (mut body, mut inner) = (Some(body), None);
        let shown = self.show_dyn(ui, &mut |ui| inner = body.take().map(|draw| draw(ui)));
        CardResponse {
            response: shown.response,
            inner,
            activated: shown.activated,
            expand_requested: shown.expand_requested,
            expanded: shown.expanded,
            presentation: shown.presentation,
        }
    }

    /// [`Card::show`]'s body, compiled once for every caller's `body`.
    fn show_dyn(self, ui: &mut Ui, body: &mut dyn FnMut(&mut Ui)) -> CardResponse<()> {
        crate::common::upright(ui, |ui| self.show_dyn_upright(ui, body))
    }

    /// [`Self::show_dyn`] in a layout that runs down from the top left.
    fn show_dyn_upright(mut self, ui: &mut Ui, body: &mut dyn FnMut(&mut Ui)) -> CardResponse<()> {
        let theme = Theme::of(ui);
        let tokens = theme.tokens;
        let id = ui.make_persistent_id(self.id_salt);
        let mut memory: CardMemory = memory::load(ui.ctx(), id).unwrap_or_default();
        if memory.rect.is_positive() {
            let size = vec2(memory.rect.width(), memory.closed_height);
            let called_for = self.steps.called_for(size, memory.called_for);
            // A change of presentation closes More (RC-CARD-7.2).
            memory.more_open &= smaller(called_for) == smaller(memory.called_for);
            memory.called_for = called_for;
        }
        let presentation = smaller(memory.called_for);
        let held = memory.expanded.unwrap_or(self.default_expanded);
        let expanded = !self.collapsible || self.expanded.unwrap_or(held);
        // A press anywhere on the card that no inner control takes runs its action (RC-CARD-3.2):
        // the card senses under its content, from last frame's rect.
        let has_action = self.has_action();
        let card_press =
            has_action.then(|| ui.interact(memory.rect, id.with("press"), Sense::CLICK));
        let hovered = crate::common::layer::pointer_over(ui, memory.rect);
        let interior = self.interior();
        let (inset, footer_inset) = self.insets();
        let radius = if self.flush { 0.0 } else { tokens.radius_lg };
        let corner = rusty_theme::radius(radius);
        let fill = match self.variant {
            // `.ui-card[data-selected] { background: color-mix(accent var(--ref-tint), canvas) }`.
            _ if self.selected => theme.tint(theme.accent(), tokens.tint),
            CardVariant::Default => theme.raised(),
            CardVariant::Panel => theme.surface(),
        };
        let border = if !self.selected && (self.interactive || has_action) && hovered {
            theme.border_strong()
        } else {
            theme.border()
        };
        let level = self.heading_level.unwrap_or_else(|| next_level(ui));
        let mut activated = false;
        let mut expand_requested = None;
        let moved_present = self.moved_present(presentation);
        let more_open = memory.more_open && moved_present;
        let title_text = if presentation == Presentation::Minimal && !self.abbreviation.is_empty() {
            self.abbreviation.clone()
        } else {
            self.title.clone()
        };
        let frame = egui::Frame::new()
            .fill(fill)
            .stroke(Stroke::new(1.0, border))
            .corner_radius(corner)
            .inner_margin(interior.map_or(Margin::ZERO, |(margin, _)| margin));
        // The parts stack top to bottom whatever the parent's layout.
        let builder = UiBuilder::new()
            .id_salt(id)
            .accessibility_role(Role::Region)
            .layout(egui::Layout::top_down(egui::Align::Min));
        let mut inner = None;
        let shown = crate::common::access::scope(ui, builder, |ui| {
            let region = ui.unique_id();
            let label = self.title.clone();
            let busy = self.loading;
            crate::common::access::accesskit_node(ui.ctx(), region, &mut |node| {
                if !label.is_empty() {
                    node.set_label(label.as_str());
                }
                if busy {
                    node.set_busy();
                }
            });
            frame.show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = interior.map_or(0.0, |(_, gap)| gap);
                // Text in a card with an action answers to the card's press, not to selection.
                if has_action {
                    ui.style_mut().interaction.selectable_labels = false;
                }
                let width = ui.available_width();
                ui.set_width(width);
                // Media, first (RC-CARD-4.1).
                if expanded && let Some(media) = self.media.take() {
                    let media_margin = interior.map_or(Margin::ZERO, |(margin, _)| margin);
                    let rect = Rect::from_min_size(
                        ui.cursor().min
                            - vec2(f32::from(media_margin.left), f32::from(media_margin.top)),
                        vec2(
                            width + f32::from(media_margin.left + media_margin.right),
                            0.0,
                        ),
                    );
                    let mut child = ui.new_child(
                        UiBuilder::new()
                            .max_rect(Rect::from_min_size(
                                rect.min,
                                vec2(rect.width(), f32::INFINITY),
                            ))
                            .layout(egui::Layout::top_down(egui::Align::Min)),
                    );
                    child.set_clip_rect(child.clip_rect().intersect(Rect::from_min_size(
                        rect.min,
                        vec2(rect.width(), f32::INFINITY),
                    )));
                    media(&mut child);
                    let used = child.min_rect();
                    ui.allocate_rect(
                        Rect::from_min_max(
                            ui.cursor().min,
                            pos2(ui.cursor().min.x + width, used.bottom()),
                        ),
                        Sense::hover(),
                    );
                }
                // Header (RC-CARD-6.3).
                let has_header = !self.title.is_empty()
                    || self.leading.is_some()
                    || self.actions.is_some()
                    || self.collapsible
                    || self.selection.is_some();
                if has_header {
                    let header_margin = if interior.is_some() {
                        Margin::ZERO
                    } else {
                        inset
                    };
                    let header = egui::Frame::NONE
                        .inner_margin(header_margin)
                        .show(ui, |ui| {
                            ui.spacing_mut().item_spacing.y = 4.0;
                            let row = self.header_row(
                                ui,
                                id,
                                &memory,
                                presentation,
                                expanded,
                                more_open,
                                &title_text,
                                level,
                                &theme,
                            );
                            activated |= row.activated;
                            if let Some(state) = row.toggle_requested {
                                expand_requested = Some(state);
                                if self.expanded.is_none() {
                                    memory.expanded = Some(state);
                                }
                            }
                            if row.more_toggled {
                                memory.more_open = !memory.more_open;
                            }
                            // Moved regions show where they stand while More is open; actions on a
                            // line of their own.
                            if more_open {
                                self.moved_text(ui, &theme);
                            }
                            let actions_moved = presentation != Presentation::Full;
                            if let Some(actions) = self.actions.take()
                                && (!actions_moved || more_open)
                            {
                                ui.add_space(4.0);
                                if actions_moved {
                                    // .ui-card__actions[data-moved] { padding-block-start: 8px; border-block-start: 1px dashed }
                                    let y = ui.cursor().min.y;
                                    let x = ui.available_rect_before_wrap().x_range();
                                    ui.painter().add(egui::Shape::dashed_line(
                                        &[pos2(x.min, y), pos2(x.max, y)],
                                        Stroke::new(1.0, theme.border()),
                                        4.0,
                                        3.0,
                                    ));
                                    ui.add_space(8.0);
                                }
                                // .ui-card__actions { gap: 8px }
                                ui.horizontal_wrapped(|ui| {
                                    ui.spacing_mut().item_spacing.x = 8.0;
                                    actions(ui);
                                });
                            }
                        });
                    // .ui-card__header { border-bottom: 1px }, not on a collapsed card
                    if interior.is_none() && expanded {
                        let rect = header.response.rect;
                        ui.painter().hline(
                            rect.x_range(),
                            rect.bottom() - 0.5,
                            Stroke::new(1.0, theme.border()),
                        );
                    }
                }
                // Summary, only while collapsed (RC-CARD-6.1); moved in the minimal presentation.
                let summary_moved = presentation == Presentation::Minimal;
                if !expanded
                    && let Some(summary) = self.summary.take()
                    && (!summary_moved || more_open)
                {
                    // .ui-card__summary { padding: 0 16px 12px }
                    let margin = if interior.is_some() {
                        Margin::ZERO
                    } else {
                        Margin {
                            left: inset.left,
                            right: inset.right,
                            top: 0,
                            bottom: inset.bottom,
                        }
                    };
                    egui::Frame::NONE.inner_margin(margin).show(ui, |ui| {
                        ui.style_mut().visuals.override_text_color = Some(theme.muted());
                        summary(ui);
                    });
                }
                if expanded {
                    // Body (RC-CARD-1.1, RC-CARD-4.2).
                    let body_margin = if interior.is_some() || self.fill {
                        Margin::ZERO
                    } else {
                        inset
                    };
                    egui::Frame::NONE.inner_margin(body_margin).show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        if self.loading {
                            ui.add(SkeletonText::new(3));
                        } else {
                            with_section_level(ui, level, |ui| body(ui));
                            inner = Some(());
                        }
                    });
                    // Footer.
                    if let Some(footer) = self.footer.take() {
                        let footer_margin = if interior.is_some() {
                            Margin::ZERO
                        } else {
                            footer_inset
                        };
                        let top = ui.cursor().min.y;
                        egui::Frame::NONE
                            .inner_margin(footer_margin)
                            .show(ui, |ui| {
                                ui.style_mut().visuals.override_text_color = Some(theme.muted());
                                ui.style_mut().override_font_id =
                                    Some(theme.font(tokens.font_size_sm, Weight::Regular));
                                let line = theme.line_height(tokens.font_size_sm);
                                crate::common::line_row(ui, line, |ui| {
                                    ui.spacing_mut().item_spacing.x = 8.0;
                                    footer(ui);
                                });
                            });
                        if interior.is_none() {
                            ui.painter().hline(
                                ui.min_rect().x_range(),
                                top + 0.5,
                                Stroke::new(1.0, theme.border()),
                            );
                        }
                    }
                }
            })
        });
        let rect = shown.response.rect;
        if let Some(press) = &card_press {
            if press.clicked() {
                activated = true;
            }
            press.clone().on_hover_cursor(CursorIcon::PointingHand);
        }
        if activated && let Some(url) = &self.url {
            crate::common::press::follow(ui, url);
        }
        if (memory.rect.size() - rect.size()).length() > 0.5 || memory.rect.min != rect.min {
            // Only a card with presentation steps draws by its last size (RC-LAYOUT-4.1).
            let first = !memory.rect.is_positive() && self.steps != PresentationSteps::default();
            crate::common::lay_out_again(ui.ctx(), first, "a card measured");
        }
        memory.rect = rect;
        if !more_open {
            memory.closed_height = rect.height();
        }
        memory::store(ui.ctx(), id, memory);
        let expanded_now = !self.collapsible
            || self
                .expanded
                .unwrap_or_else(|| memory.expanded.unwrap_or(self.default_expanded));
        CardResponse {
            response: shown.response,
            inner,
            activated,
            expand_requested,
            expanded: expanded_now,
            presentation,
        }
    }

    /// Whether a region the presentation moves behind More is present.
    fn moved_present(&self, presentation: Presentation) -> bool {
        match presentation {
            Presentation::Full => false,
            Presentation::Compact => {
                !self.description.is_empty() || !self.meta.is_empty() || self.actions.is_some()
            }
            Presentation::Minimal => {
                !self.description.is_empty()
                    || !self.meta.is_empty()
                    || self.actions.is_some()
                    || self.summary.is_some()
                    || self.collapsible
            }
        }
    }

    /// The moved description and metadata, shown below the header row while More is open.
    fn moved_text(&self, ui: &mut Ui, theme: &Theme) {
        let tokens = theme.tokens;
        if !self.description.is_empty() {
            ui.label(
                crate::common::rich(
                    theme,
                    &self.description,
                    theme.font(tokens.font_size_md, Weight::Regular),
                )
                .color(theme.muted()),
            );
        }
        if !self.meta.is_empty() {
            ui.label(
                crate::common::rich(
                    theme,
                    &self.meta,
                    theme.font(tokens.font_size_sm, Weight::Regular),
                )
                .color(theme.muted()),
            );
        }
    }

    /// Draws the description and the meta under the title, from `at` and `width` wide, and gives
    /// where they end.
    fn muted_lines(&self, ui: &mut Ui, theme: &Theme, at: egui::Pos2, width: f32) -> f32 {
        let tokens = theme.tokens;
        let mut y = at.y;
        // .ui-card__heading { gap: 4px } .ui-card__description { md, muted } .ui-card__meta { sm, muted }
        for (text, size) in [
            (&self.description, tokens.font_size_md),
            (&self.meta, tokens.font_size_sm),
        ] {
            if text.is_empty() {
                continue;
            }
            let galley = ui.fonts_mut(|fonts| {
                fonts.layout(
                    text.clone(),
                    theme.font(size, Weight::Regular),
                    theme.muted(),
                    width,
                )
            });
            y += 4.0;
            let rect = Rect::from_min_size(pos2(at.x, y), galley.size());
            let response = ui.allocate_rect(rect, Sense::hover());
            crate::common::access::widget_info(&response, &|| {
                WidgetInfo::labeled(Role::Label, true, text)
            });
            ui.painter().galley(rect.min, galley.clone(), theme.muted());
            y += galley.size().y;
        }
        y
    }

    /// Draws the grid item's selection checkbox at `at`, centred on the 28 px controls row, and
    /// gives its side; `None` without a selection.
    fn selection_mark(&self, ui: &Ui, at: egui::Pos2, theme: &Theme) -> Option<f32> {
        let selection = self.selection.as_ref()?;
        let side = Size::Sm.mark_size(theme.tokens);
        let mark = Rect::from_min_size(pos2(at.x, at.y + (28.0 - side) / 2.0), Vec2::splat(side));
        let sense = crate::common::mark_sense(selection.enabled);
        let check = ui.interact(mark.expand(2.0), selection.id, sense);
        let selected = selection.selected;
        crate::common::access::widget_info(&check, &|| {
            WidgetInfo::selected(
                Role::CheckBox,
                selection.enabled,
                selected,
                crate::strings::select_named(&self.title),
            )
        });
        if check.clicked() {
            memory::store(ui.ctx(), selection.id.with("clicked"), true);
        }
        paint_checkbox_mark(
            ui,
            mark,
            CheckMark {
                checked: selected,
                hovered: check.hovered(),
                enabled: selection.enabled,
                ..CheckMark::default()
            },
            theme,
        );
        Some(side)
    }

    /// The header row: selection checkbox, leading content, title block, toggle and More.
    #[expect(clippy::too_many_arguments, reason = "The row's parts in order")]
    fn header_row(
        &mut self,
        ui: &mut Ui,
        id: Id,
        memory: &CardMemory,
        presentation: Presentation,
        expanded: bool,
        more_open: bool,
        title_text: &str,
        level: u8,
        theme: &Theme,
    ) -> HeaderRow {
        let tokens = theme.tokens;
        let mut result = HeaderRow::default();
        let width = ui.available_width();
        let top = ui.cursor().min;
        let one_line = presentation != Presentation::Full;
        // .ui-card__header { gap: 8px 16px }, 4px in the smaller presentations
        let gap = if one_line { 4.0 } else { 16.0 };
        let control = Size::Sm.control_height(tokens);
        let toggle_moved = presentation == Presentation::Minimal;
        let show_toggle = self.collapsible && (!toggle_moved || more_open);
        let show_more = self.moved_present(presentation);
        let controls = usize::from(self.collapsible && !toggle_moved) + usize::from(show_more);
        let controls_width = controls as f32 * control + if controls > 0 { gap } else { 0.0 };
        let mut x = top.x;
        let mut row_height: f32 = 0.0;
        // The grid item's selection checkbox (RC-CARD-5.3).
        if let Some(side) = self.selection_mark(ui, pos2(x, top.y), theme) {
            x += side + gap.min(8.0);
            row_height = row_height.max(28.0);
        }
        // Leading content (RC-CARD-6.1): last frame's width.
        if let Some(leading) = self.leading.take() {
            // .ui-card__leading { gap: 6px; min-height: 28px }
            let room = (top.x + width - controls_width - x - 40.0).max(0.0);
            let rect = Rect::from_min_size(pos2(x, top.y), vec2(room, 28.0));
            let mut child = ui.new_child(
                UiBuilder::new()
                    .id_salt(id.with("leading"))
                    .max_rect(rect)
                    .layout(egui::Layout::left_to_right(egui::Align::Center)),
            );
            child.spacing_mut().item_spacing.x = 6.0;
            if one_line {
                child.set_clip_rect(rect.intersect(child.clip_rect()));
            }
            leading(&mut child);
            x += child.min_rect().width().min(room) + gap.min(8.0);
            row_height = row_height.max(child.min_rect().height().max(28.0));
        }
        // The title block takes what is left.
        let block_width = (top.x + width - controls_width - x).max(16.0);
        let title_font = if self.small {
            theme.font(tokens.font_size_md, Weight::Strong)
        } else {
            theme.font(tokens.font_size_lg, Weight::Strong)
        };
        let title_color = theme.text();
        let wrap = if one_line { 1 } else { usize::MAX };
        let mut job = egui::text::LayoutJob::single_section(
            title_text.to_owned(),
            egui::TextFormat {
                // `.ui-card__title { line-height: 1.4 }`.
                line_height: Some(title_font.size * 1.4),
                valign: egui::Align::Center,
                ..egui::TextFormat::simple(title_font, title_color)
            },
        );
        job.wrap = egui::text::TextWrapping {
            max_width: block_width,
            max_rows: wrap,
            break_anywhere: one_line,
            overflow_character: Some('…'),
        };
        let mut block_y = top.y;
        if !title_text.is_empty() {
            let galley = ui.fonts_mut(|fonts| fonts.layout_job(job));
            // Beside leading content or controls the title centres on their 28 px row; alone it
            // stands at the top (`align-items: flex-start`).
            let row = if row_height > 0.0 || controls > 0 {
                28.0
            } else {
                0.0
            };
            let title_rect = Rect::from_min_size(
                pos2(x, block_y + ((row - galley.size().y) / 2.0).max(0.0)),
                galley.size(),
            );
            let has_action = self.has_action();
            let title_id = id.with("title");
            let sense = crate::common::click_sense(has_action);
            let title = crate::common::press::once(ui.interact(title_rect, title_id, sense));
            let role = if self.url.is_some() {
                Role::Link
            } else if self.action {
                Role::Button
            } else {
                Role::Heading
            };
            crate::common::access::widget_info(&title, &|| {
                WidgetInfo::labeled(role, true, &self.title)
            });
            if role == Role::Heading {
                crate::common::access::accesskit_node(ui.ctx(), title_id, &mut |node| {
                    crate::common::access::set_level(node, usize::from(level));
                });
            }
            if title.clicked() {
                result.activated = true;
            }
            let card_hovered = crate::common::layer::pointer_over(ui, memory.rect);
            ui.painter().galley(title_rect.min, galley, title_color);
            if has_action && card_hovered {
                // .ui-card:has(.ui-card__action):hover .ui-card__action { text-decoration: underline }
                ui.painter().hline(
                    title_rect.x_range(),
                    title_rect.bottom() - 1.0,
                    Stroke::new(1.0, title_color),
                );
            }
            if focus_visible(&title) {
                paint_focus_halo(
                    ui.painter(),
                    title_rect,
                    rusty_theme::radius(tokens.radius_xs),
                    theme,
                );
            }
            if has_action {
                title.on_hover_cursor(CursorIcon::PointingHand);
            }
            block_y = title_rect.bottom().max(top.y + row);
        }
        if presentation == Presentation::Full {
            block_y = self.muted_lines(ui, theme, pos2(x, block_y), block_width);
        }
        row_height = row_height.max(block_y - top.y);
        // The toggle, then More.
        let mut cx = top.x + width - controls_width + if controls > 0 { gap } else { 0.0 };
        if self.collapsible && !toggle_moved {
            result.toggle_requested =
                toggle_button(ui, pos2(cx, top.y), control, expanded, &self.title, id);
            cx += control;
        }
        if show_more {
            let glyph = if more_open { Glyph::Minus } else { Glyph::Plus };
            let rect = Rect::from_min_size(
                pos2(cx, top.y + (28.0 - control) / 2.0),
                Vec2::splat(control),
            );
            let more = ui.put(
                rect,
                Button::icon(glyph, format!("Show more {}", self.title))
                    .variant(Variant::Ghost)
                    .size(Size::Sm)
                    .selected(more_open),
            );
            let open = more_open;
            crate::common::access::accesskit_node(ui.ctx(), more.id, &mut |node| {
                node.set_expanded(open);
            });
            result.more_toggled = more.clicked();
        }
        ui.allocate_rect(
            Rect::from_min_size(top, vec2(width, row_height)),
            Sense::hover(),
        );
        // In the minimal presentation the toggle shows behind More.
        if toggle_moved && show_toggle {
            let at = ui.cursor().min;
            if let Some(state) = toggle_button(ui, at, control, expanded, &self.title, id) {
                result.toggle_requested = Some(state);
            }
            ui.add_space(control);
        }
        result
    }
}

/// What the header row reported.
#[derive(Default)]
struct HeaderRow {
    activated: bool,
    toggle_requested: Option<bool>,
    more_toggled: bool,
}

/// The expand and collapse control, named "Details" and the title (RC-CARD-6.2).
fn toggle_button(
    ui: &mut Ui,
    at: egui::Pos2,
    control: f32,
    expanded: bool,
    title: &str,
    id: Id,
) -> Option<bool> {
    let rect = Rect::from_min_size(
        pos2(at.x, at.y + (28.0 - control) / 2.0),
        Vec2::splat(control),
    );
    let toggle = ui
        .push_id(id.with("toggle"), |ui| {
            ui.put(
                rect,
                // `.ui-card__toggle svg { transition: rotate }`: the chevron turns (RC-CARD-6.5).
                Button::icon(Glyph::ChevronDown, format!("Details {title}"))
                    .variant(Variant::Ghost)
                    .size(Size::Sm)
                    .turned(expanded),
            )
        })
        .inner;
    crate::common::access::accesskit_node(ui.ctx(), toggle.id, &mut |node| {
        node.set_expanded(expanded);
    });
    toggle.clicked().then_some(!expanded)
}
