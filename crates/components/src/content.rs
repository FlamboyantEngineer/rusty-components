//! Marker, label and meta line: small pieces of text with a glyph or a separator
//! (`specs/CONTENT.md`).

use std::sync::Arc;

use egui::{
    Align, FontId, Galley, Rect, Response, Role, Sense, Stroke, Ui, UiBuilder, Vec2, Widget,
    WidgetInfo,
    accesskit::{Live, Node},
    pos2,
    text::LayoutJob,
    text_selection::LabelSelectionState,
    vec2,
};
use rusty_theme::{Size, Theme, Weight};

use crate::fit::one_line_job;
use crate::{
    Glyph, Spinner, Tone, TooltipExt as _,
    common::{
        access::{accesskit_node, widget_info},
        galley, live_region, rich, row_scope, setters,
    },
};

/// How a marker sets itself apart (`data-variant`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum MarkerVariant {
    /// A plain muted line.
    #[default]
    Default,
    /// Rules on both sides of its content, as between days of a conversation.
    Separator,
    /// A rule beneath it.
    Border,
}

impl MarkerVariant {
    /// Every variant.
    pub const ALL: [Self; 3] = [Self::Default, Self::Separator, Self::Border];

    /// The variant's name, as labs print it.
    pub fn name(self) -> &'static str {
        match self {
            Self::Default => "default",
            Self::Separator => "separator",
            Self::Border => "border",
        }
    }
}

/// A marker: a muted line that sets apart a point in a list or a conversation, such as a day
/// or "New messages", with an optional glyph (RC-MARKER-1).
#[must_use = "add it with `ui.add(marker)`"]
pub struct Marker {
    text: String,
    variant: MarkerVariant,
    glyph: Option<Glyph>,
}

impl Marker {
    /// A marker reading `text`.
    pub fn new(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            variant: MarkerVariant::default(),
            glyph: None,
        }
    }

    setters! {
        /// How it sets itself apart.
        variant(variant: MarkerVariant) = variant;
        /// A decorative glyph before the text.
        glyph(glyph: Glyph) = Some(glyph);
    }
}

impl Widget for Marker {
    fn ui(self, ui: &mut Ui) -> Response {
        let theme = Theme::of(ui);
        let tokens = theme.tokens;
        let color = theme.muted();
        let icon = tokens.icon_size_md;
        // gap: 8px between the glyph, the text and the rules.
        let gap = 8.0;
        let lead = self.glyph.map_or(0.0, |_| icon + gap);
        // .ui-marker__content { overflow-wrap: anywhere }, and of the separator max-inline-size: 80%.
        let separator = self.variant == MarkerVariant::Separator;
        let room = ui.available_width() * if separator { 0.8 } else { 1.0 };
        let mut job = egui::text::LayoutJob::simple(
            self.text.clone(),
            theme.font(tokens.font_size_sm, Weight::Regular),
            egui::Color32::PLACEHOLDER,
            (room - lead).max(1.0),
        );
        let mut text = ui.fonts_mut(|fonts| fonts.layout_job(job.clone()));
        if separator && text.rows.len() > 1 {
            // text-align: center
            job.halign = egui::Align::Center;
            text = ui.fonts_mut(|fonts| fonts.layout_job(job));
        }
        let content_width = text.size().x + lead;
        // min-height: 16px.
        let line = text.size().y.max(icon).max(16.0);
        // The border variant: padding-bottom 8px over a 1px rule.
        let height = if self.variant == MarkerVariant::Border {
            line + 9.0
        } else {
            line
        };
        let width = match self.variant {
            MarkerVariant::Default => content_width,
            MarkerVariant::Separator | MarkerVariant::Border => ui.available_width(),
        };
        let (rect, response) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
        crate::common::access::widget_info(&response, &|| {
            WidgetInfo::labeled(Role::Label, true, &self.text)
        });
        if !ui.is_rect_visible(rect) {
            return response;
        }
        let painter = ui.painter();
        let rule = Stroke::new(1.0, theme.border());
        // The separator's content is centred and at most 80% of the width.
        let start = if self.variant == MarkerVariant::Separator {
            rect.center().x - content_width.min(rect.width() * 0.8) / 2.0
        } else {
            rect.min.x
        };
        let mid = rect.min.y + line / 2.0;
        let mut x = start;
        if let Some(glyph) = self.glyph {
            glyph.paint(
                painter,
                Rect::from_center_size(pos2(x + icon / 2.0, mid), Vec2::splat(icon)),
                color,
            );
            x += icon + gap;
        }
        // Centred lines run both ways from the galley's own middle.
        x -= text.rect.min.x;
        painter.galley(pos2(x, mid - text.size().y / 2.0), text, color);
        match self.variant {
            MarkerVariant::Default => {}
            MarkerVariant::Separator => {
                let end = start + content_width.min(rect.width() * 0.8);
                if start - gap > rect.min.x {
                    painter.hline(rect.min.x..=start - gap, mid, rule);
                }
                if end + gap < rect.max.x {
                    painter.hline(end + gap..=rect.max.x, mid, rule);
                }
            }
            MarkerVariant::Border => {
                painter.hline(rect.x_range(), rect.max.y - 0.5, rule);
            }
        }
        response
    }
}

/// What a [`Label`]'s text is for, which sets its color, size and weight where the label does not
/// (RC-LABEL-1.7).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum LabelStyle {
    /// Text of the page, in the text color and the body size.
    #[default]
    Body,
    /// Quiet secondary text, such as a hint or a detail: muted and small.
    Muted,
    /// Text that stands out of the text around it, such as the name of what follows: strong.
    Strong,
    /// Text that a machine reads or wrote, such as a path, a command or an identifier: small, in
    /// the monospace font.
    Code,
    /// The title of a run of content: extra small, strong, muted capitals. Assistive technology
    /// reads the text as it was given.
    Overline,
}

impl LabelStyle {
    /// Every style.
    pub const ALL: [Self; 5] = [
        Self::Body,
        Self::Muted,
        Self::Strong,
        Self::Code,
        Self::Overline,
    ];

    /// The style's name, as labs print it.
    pub fn name(self) -> &'static str {
        match self {
            Self::Body => "body",
            Self::Muted => "muted",
            Self::Strong => "strong",
            Self::Code => "code",
            Self::Overline => "overline",
        }
    }
}

/// A text, with a glyph or a spinner before it sized with it; it has no role of its own: the text
/// names it (RC-LABEL-1).
///
/// ```no_run
/// # fn page(ui: &mut egui::Ui) {
/// use rusty_components::{Label, LabelStyle};
///
/// ui.add(Label::new("Changes apply to new documents.").style(LabelStyle::Muted).wrap(true));
/// ui.add(Label::new("Searching…").spinner(true));
/// # }
/// ```
#[must_use = "add it with `ui.add(label)`"]
#[derive(Clone, Debug, Default)]
pub struct Label {
    text: String,
    glyph: Option<Glyph>,
    size: Option<Size>,
    truncate: bool,
    grow: bool,
    text_hidden: bool,
    color: Option<egui::Color32>,
    tone: Tone,
    font_size: Option<f32>,
    weight: Option<Weight>,
    style: LabelStyle,
    spinner: bool,
    wrap: bool,
    selectable: bool,
    heading: Option<u8>,
}

impl Label {
    /// A label reading `text`; an empty text draws the glyph alone.
    pub fn new(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            ..Self::default()
        }
    }

    setters! {
        /// A decorative glyph before the text.
        glyph(glyph: Glyph) = Some(glyph);
        /// Turns a spinner in the glyph's place, of its size, while the work the text names runs:
        /// assistive technology reads the text politely and as busy (RC-LABEL-1.8). Under reduced
        /// motion it stands still.
        spinner(spinner: bool) = spinner;
        /// What the text is for: its color, size and weight.
        style(style: LabelStyle) = style;
        /// The glyph and gap size: `Sm` 12/4, `Md` 16/8 (the default), `Lg` 20/12.
        size(size: Size) = Some(size);
        /// Keeps the text on one line and cuts it with an ellipsis; the full text shows in a
        /// tooltip while it is cut (RC-LABEL-1.3).
        truncate(truncate: bool) = truncate;
        /// Lets the text take several lines within the width (RC-LABEL-1.9); it keeps to one by
        /// default. In a wrapping row a text without a glyph goes on from line to line of the row.
        /// [`Label::truncate`] wins over it.
        wrap(wrap: bool) = wrap;
        /// Lets the reader select and copy the text (RC-LABEL-1.10).
        selectable(selectable: bool) = selectable;
        /// Makes the text a heading of `level`, from 1, for assistive technology (RC-LABEL-1.11),
        /// such as an [`LabelStyle::Overline`] that titles a part of the page; 0 for none.
        heading(level: u8) = Some(level).filter(|level| *level > 0);
        /// Takes the row's free width.
        grow(grow: bool) = grow;
        /// Draws the glyph only; the text still names it.
        hide_label(hide: bool) => text_hidden = hide;
        /// Colors the text and its glyph as news of that tone, such as a warning or a failure
        /// (RC-LABEL-1.12); `Neutral` (the default) leaves the style's color.
        tone(tone: Tone) = tone;
        /// The text and glyph color; the tone's or the style's by default.
        color(color: egui::Color32) = Some(color);
        /// The type size; the style's by default.
        font_size(size: f32) = Some(size).filter(|size| size.is_finite() && *size > 0.0);
        /// The type weight; the style's by default. The monospace font has one weight.
        weight(weight: Weight) = Some(weight);
    }

    fn icon_and_gap(&self, theme: &Theme) -> (f32, f32) {
        let tokens = theme.tokens;
        match self.size.unwrap_or(Size::Md) {
            Size::Xs | Size::Sm => (tokens.icon_size_sm, 4.0),
            Size::Md => (tokens.icon_size_md, 8.0),
            Size::Lg => (tokens.icon_size_lg, 12.0),
        }
    }
}

impl Label {
    /// Whether a glyph or a spinner stands before the text.
    fn has_mark(&self) -> bool {
        self.spinner || self.glyph.is_some()
    }

    /// Its color and font: its own, else its tone's or style's.
    fn look(&self, theme: &Theme) -> (egui::Color32, FontId) {
        let tokens = theme.tokens;
        let (color, size, weight) = match self.style {
            LabelStyle::Body => (theme.text(), tokens.font_size, Weight::Regular),
            LabelStyle::Muted => (theme.muted(), tokens.font_size_sm, Weight::Regular),
            LabelStyle::Strong => (theme.text(), tokens.font_size, Weight::Strong),
            LabelStyle::Code => (theme.text(), tokens.font_size_sm, Weight::Regular),
            // `.ui-property-group__heading`, the muted capitals of a run of rows.
            LabelStyle::Overline => (theme.muted(), tokens.font_size_xs, Weight::Strong),
        };
        let color = match self.tone {
            Tone::Neutral => color,
            tone @ (Tone::Info | Tone::Success | Tone::Warning | Tone::Danger) => tone.color(theme),
        };
        let size = self.font_size.unwrap_or(size);
        let font = match self.style {
            LabelStyle::Code => theme.mono(size),
            LabelStyle::Body | LabelStyle::Muted | LabelStyle::Strong | LabelStyle::Overline => {
                theme.font(size, self.weight.unwrap_or(weight))
            }
        };
        (self.color.unwrap_or(color), font)
    }

    /// The text as drawn.
    fn drawn(&self) -> std::borrow::Cow<'_, str> {
        match self.style {
            LabelStyle::Body | LabelStyle::Muted | LabelStyle::Strong | LabelStyle::Code => {
                self.text.as_str().into()
            }
            LabelStyle::Overline => self.text.to_uppercase().into(),
        }
    }

    /// Tells assistive technology the text, and that its work runs while it has a spinner.
    fn describe(&self, ui: &Ui, response: &Response) {
        let role = if self.spinner {
            Role::Status
        } else if self.heading.is_some() {
            Role::Heading
        } else {
            Role::Label
        };
        widget_info(response, &|| WidgetInfo::labeled(role, true, &self.text));
        if self.spinner {
            live_region(ui, response.id, role, Live::Polite);
            accesskit_node(ui.ctx(), response.id, &mut Node::set_busy);
        } else if let Some(level) = self.heading {
            let level = usize::from(level);
            accesskit_node(ui.ctx(), response.id, &mut |node| {
                crate::common::access::set_level(node, level);
            });
        }
    }

    /// The text laid out in `room`: one line, one line cut to it, or as many as it takes.
    fn lines(&self, ui: &Ui, font: FontId, color: egui::Color32, room: f32) -> Arc<Galley> {
        let text = self.drawn();
        if self.truncate {
            let job = LayoutJob::simple_singleline(text.into_owned(), font, color);
            return one_line_job(ui, job, room);
        }
        if !self.wrap {
            return galley(ui, text, font);
        }
        let job = egui::WidgetText::from(rich(&Theme::of(ui), text, font).color(color))
            .into_layout_job(ui.style(), egui::FontSelection::Default, Align::Center);
        let mut job = Arc::unwrap_or_clone(job);
        job.wrap.max_width = room;
        if !self.has_mark() {
            job.halign = ui.layout().horizontal_placement();
        }
        ui.fonts_mut(|fonts| fonts.layout_job(job))
    }

    /// Paints the glyph or the spinner in `rect`.
    fn paint_mark(&self, ui: &Ui, rect: Rect, color: egui::Color32) {
        if self.spinner {
            Spinner::new()
                .size(rect.width())
                .color(color)
                .paint(ui, rect);
        } else if let Some(glyph) = self.glyph {
            glyph.paint(ui.painter(), rect, color);
        }
    }
}

impl Widget for Label {
    fn ui(self, ui: &mut Ui) -> Response {
        let theme = Theme::of(ui);
        let (color, font) = self.look(&theme);
        let show_text = !self.text_hidden && !self.text.is_empty();
        let marked = self.has_mark();
        let wraps = self.wrap && !self.truncate;
        let row = ui.layout().main_dir().is_horizontal() && ui.layout().main_wrap();
        if wraps && row && show_text && !marked && !self.grow {
            // egui's label alone goes on from line to line of a wrapping row.
            let text = rich(&theme, self.drawn(), font).color(color);
            let label = egui::Label::new(text).wrap().selectable(self.selectable);
            let response = ui.add(label);
            self.describe(ui, &response);
            return response;
        }
        let (icon, gap) = self.icon_and_gap(&theme);
        let lead = match (marked, show_text) {
            (true, true) => icon + gap,
            (true, false) => icon,
            (false, _) => 0.0,
        };
        let available = ui.available_width();
        let full = galley(ui, self.drawn(), font.clone());
        let natural = lead + if show_text { full.size().x } else { 0.0 };
        let width = if self.grow {
            available.max(lead)
        } else if self.truncate || wraps {
            natural.min(available)
        } else {
            natural
        };
        let text_room = (width - lead).max(0.0);
        let over = show_text && full.size().x > text_room + 0.5;
        let cut = over && self.truncate;
        let text = if cut || wraps {
            // Not the text's own width, whose rounding could wrap its last word.
            self.lines(
                ui,
                font,
                color,
                text_room.max(1.0) + if over { 0.0 } else { 1.0 },
            )
        } else {
            full
        };
        // The mark is centred on the first line, and that line on the mark.
        let first = text.rows.first().map_or(0.0, |row| row.height());
        let mark = if marked { icon } else { 0.0 };
        let top = ((mark - first) / 2.0).max(0.0);
        let height = if show_text {
            (top + text.size().y).max(mark)
        } else {
            text.size().y.max(mark)
        };
        let sense = if self.selectable && show_text {
            // As egui's label: a drag selects, and the text is no Tab stop.
            let mut sense = Sense::click_and_drag();
            sense -= Sense::FOCUSABLE;
            sense
        } else {
            Sense::hover()
        };
        let (rect, response) = ui.allocate_exact_size(vec2(width, height), sense);
        self.describe(ui, &response);
        if ui.is_rect_visible(rect) {
            if marked {
                let middle = if show_text {
                    rect.min.y + top + first / 2.0
                } else {
                    rect.center().y
                };
                let at = pos2(rect.min.x + icon / 2.0, middle);
                self.paint_mark(ui, Rect::from_center_size(at, Vec2::splat(icon)), color);
            }
            if show_text {
                let x = match text.job.halign {
                    Align::Min => rect.min.x + lead,
                    Align::Center => rect.center().x,
                    Align::Max => rect.max.x,
                };
                let at = pos2(x, rect.min.y + top);
                if self.selectable {
                    LabelSelectionState::label_text_selection(
                        ui,
                        &response,
                        at,
                        text,
                        color,
                        Stroke::NONE,
                    );
                } else {
                    ui.painter().galley(at, text, color);
                }
            }
        }
        if cut {
            response.tooltip(self.text)
        } else {
            response
        }
    }
}

/// One entry of a [`MetaLine`].
#[derive(Clone, Debug)]
pub enum MetaItem {
    /// Plain text; a blank text is skipped.
    Text(String),
    /// A [`Label`]: a glyph, a text, or both.
    Label(Label),
}

impl From<&str> for MetaItem {
    fn from(text: &str) -> Self {
        Self::Text(text.to_owned())
    }
}

impl From<String> for MetaItem {
    fn from(text: String) -> Self {
        Self::Text(text)
    }
}

impl From<Label> for MetaItem {
    fn from(label: Label) -> Self {
        Self::Label(label)
    }
}

impl MetaItem {
    fn is_empty(&self) -> bool {
        match self {
            Self::Text(text) => text.trim().is_empty(),
            Self::Label(label) => !label.has_mark() && label.text.trim().is_empty(),
        }
    }
}

/// A muted line of metadata, its entries joined by spaced middots; blank entries are skipped
/// (RC-META-LINE-1).
#[must_use = "add it with `ui.add(meta_line)`"]
#[derive(Clone, Debug, Default)]
pub struct MetaLine {
    items: Vec<MetaItem>,
    name: Option<String>,
    font_size: Option<f32>,
}

impl MetaLine {
    /// A line of `items`.
    pub fn new<I: Into<MetaItem>>(items: impl IntoIterator<Item = I>) -> Self {
        Self {
            items: items.into_iter().map(Into::into).collect(),
            ..Self::default()
        }
    }

    setters! {
        /// Names the line, which makes it a group (RC-META-LINE-1.6).
        name(name: impl Into<String>) = Some(name.into());
        /// The type size; the small size by default.
        font_size(size: f32) = Some(size).filter(|size| size.is_finite() && *size > 0.0);
    }
}

/// The separator between meta line entries: a space, a middot and a space.
pub const META_SEPARATOR: &str = " · ";

/// The text form of a meta line: the non-blank `items` joined by spaced middots
/// (RC-META-LINE-1.4).
pub fn format_meta_line<S: AsRef<str>>(items: impl IntoIterator<Item = S>) -> String {
    items
        .into_iter()
        .filter(|item| !item.as_ref().trim().is_empty())
        .map(|item| item.as_ref().to_owned())
        .collect::<Vec<_>>()
        .join(META_SEPARATOR)
}

impl Widget for MetaLine {
    fn ui(self, ui: &mut Ui) -> Response {
        let theme = Theme::of(ui);
        let muted = theme.muted();
        let size = self.font_size.unwrap_or(theme.tokens.font_size_sm);
        let items: Vec<MetaItem> = self
            .items
            .into_iter()
            .filter(|item| !item.is_empty())
            .collect();
        let mut builder = UiBuilder::new();
        if let Some(name) = &self.name {
            builder = builder
                .accessibility_role(Role::Group)
                .accessibility_label(name.clone());
        }
        let height = ui.spacing().interact_size.y;
        row_scope(ui, builder, (height, Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            for (index, item) in items.into_iter().enumerate() {
                if index > 0 {
                    // The middot is decorative; the spaces around it keep a word boundary.
                    let dot = galley(ui, META_SEPARATOR, theme.font(size, Weight::Regular));
                    let (rect, _) = ui.allocate_exact_size(dot.size(), Sense::hover());
                    ui.painter().galley(rect.min, dot, muted);
                }
                match item {
                    MetaItem::Text(text) => {
                        ui.add(Label::new(text).color(muted).font_size(size).size(Size::Sm));
                    }
                    MetaItem::Label(label) => {
                        let label = Label {
                            color: label.color.or(Some(muted)),
                            font_size: label.font_size.or(Some(size)),
                            size: label.size.or(Some(Size::Sm)),
                            ..label
                        };
                        ui.add(label);
                    }
                }
            }
        })
        .response
    }
}
