//! Marker, label and meta line: small pieces of text with a glyph or a separator
//! (`specs/CONTENT.md`).

use egui::{
    Align, Rect, Response, Role, Sense, Stroke, Ui, UiBuilder, Vec2, Widget, WidgetInfo, pos2, vec2,
};
use rusty_theme::{Size, Theme, Weight};

use crate::{
    Glyph, TooltipExt as _,
    common::{galley, row_scope},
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

    /// How it sets itself apart.
    pub fn variant(mut self, variant: MarkerVariant) -> Self {
        self.variant = variant;
        self
    }

    /// A decorative glyph before the text.
    pub fn glyph(mut self, glyph: Glyph) -> Self {
        self.glyph = Some(glyph);
        self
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

/// A glyph followed by a text, sized together, with no role of its own: the text names it
/// (RC-LABEL-1).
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
    font_size: Option<f32>,
    weight: Weight,
}

impl Label {
    /// A label reading `text`; an empty text draws the glyph alone.
    pub fn new(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            ..Self::default()
        }
    }

    /// A decorative glyph before the text.
    pub fn glyph(mut self, glyph: Glyph) -> Self {
        self.glyph = Some(glyph);
        self
    }

    /// The glyph and gap size: `Sm` 12/4, `Md` 16/8 (the default), `Lg` 20/12.
    pub fn size(mut self, size: Size) -> Self {
        self.size = Some(size);
        self
    }

    /// Keeps the text on one line and cuts it with an ellipsis; the full text shows in a
    /// tooltip while it is cut (RC-LABEL-1.3).
    pub fn truncate(mut self, truncate: bool) -> Self {
        self.truncate = truncate;
        self
    }

    /// Takes the row's free width.
    pub fn grow(mut self, grow: bool) -> Self {
        self.grow = grow;
        self
    }

    /// Draws the glyph only; the text still names it.
    pub fn hide_label(mut self, hide: bool) -> Self {
        self.text_hidden = hide;
        self
    }

    /// The text and glyph color; the text color by default.
    pub fn color(mut self, color: egui::Color32) -> Self {
        self.color = Some(color);
        self
    }

    /// The type size; the body size by default.
    pub fn font_size(mut self, size: f32) -> Self {
        self.font_size = Some(size);
        self
    }

    /// The type weight; regular by default.
    pub fn weight(mut self, weight: Weight) -> Self {
        self.weight = weight;
        self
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

impl Widget for Label {
    fn ui(self, ui: &mut Ui) -> Response {
        let theme = Theme::of(ui);
        let color = self.color.unwrap_or_else(|| theme.text());
        let font = theme.font(
            self.font_size.unwrap_or(theme.tokens.font_size),
            self.weight,
        );
        let (icon, gap) = self.icon_and_gap(&theme);
        let show_text = !self.text_hidden && !self.text.is_empty();
        let full = galley(ui, self.text.as_str(), font.clone());
        let glyph_width = self.glyph.map_or(0.0, |_| icon);
        let between = if self.glyph.is_some() && show_text {
            gap
        } else {
            0.0
        };
        let natural = glyph_width + between + if show_text { full.size().x } else { 0.0 };
        let available = ui.available_width();
        let width = if self.grow {
            available.max(glyph_width)
        } else if self.truncate {
            natural.min(available)
        } else {
            natural
        };
        let text_room = (width - glyph_width - between).max(0.0);
        let cut = show_text && self.truncate && full.size().x > text_room + 0.5;
        let text = if cut {
            let mut job = egui::text::LayoutJob::simple_singleline(self.text.clone(), font, color);
            job.wrap = egui::text::TextWrapping::truncate_at_width(text_room);
            ui.fonts_mut(|fonts| fonts.layout_job(job))
        } else {
            full
        };
        let height = text
            .size()
            .y
            .max(if self.glyph.is_some() { icon } else { 0.0 });
        let (rect, response) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
        crate::common::access::widget_info(&response, &|| {
            WidgetInfo::labeled(Role::Label, true, &self.text)
        });
        if ui.is_rect_visible(rect) {
            let painter = ui.painter();
            let mut x = rect.min.x;
            if let Some(glyph) = self.glyph {
                glyph.paint(
                    painter,
                    Rect::from_center_size(
                        pos2(x + icon / 2.0, rect.center().y),
                        Vec2::splat(icon),
                    ),
                    color,
                );
                x += icon + between;
            }
            if show_text {
                painter.galley(pos2(x, rect.center().y - text.size().y / 2.0), text, color);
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
            Self::Label(label) => label.glyph.is_none() && label.text.trim().is_empty(),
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

    /// Names the line, which makes it a group (RC-META-LINE-1.6).
    pub fn name(mut self, name: impl Into<String>) -> Self {
        self.name = Some(name.into());
        self
    }

    /// The type size; the small size by default.
    pub fn font_size(mut self, size: f32) -> Self {
        self.font_size = Some(size);
        self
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
        row_scope(ui, builder, Align::Center, |ui| {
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
