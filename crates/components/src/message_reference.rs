//! Neutral message references (`specs/MESSAGE-REFERENCE.md`): a record's chip with the host's
//! content, an optional link, icon links after the label and a remove action, after
//! ui-components' `MessageReference` (UIC-MESSAGE-COMPOSER-10).
//!
//! The chip is one run of laid-out text, so Chat draws it in the flow of a message as this widget
//! draws it alone: the icons sit in room reserved between the words and the links are areas over
//! the text.

use egui::{
    Color32, CursorIcon, FontId, Galley, Id, Margin, OpenUrl, Pos2, Rect, Response, Sense, Stroke,
    StrokeKind, Ui, WidgetInfo,
    accesskit::Role,
    epaint::text::cursor::CCursor,
    pos2,
    text::{LayoutJob, TextFormat},
    vec2,
};
use rusty_theme::{Theme, Weight};

use crate::{
    Button, Glyph, Size,
    common::{focus_visible, paint_focus_inset},
    inline_links::InlineLink,
};

/// An opaque reference carried by a message token.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct MessageReferenceData {
    /// The host's id for the record.
    pub id: String,
    /// The label the token shows.
    pub label: String,
}

/// An icon link after a reference's label, such as one that opens the record in one editor
/// (RC-MESSAGE-REFERENCE-1.3).
#[derive(Clone, Debug, PartialEq)]
pub struct MessageReferenceLink {
    /// Names the link and is its tooltip, for example "Open in diagram editor".
    pub label: String,
    /// The host's glyph for the destination; [`Glyph::outline`] takes its own SVG path.
    pub icon: Glyph,
    /// The destination, opened through egui's `open_url`.
    pub href: String,
    /// Opens the destination in a new tab.
    pub external: bool,
}

impl MessageReferenceLink {
    /// A link named `label`, drawn as `icon`, to `href`.
    #[must_use]
    pub fn new(label: impl Into<String>, icon: Glyph, href: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            icon,
            href: href.into(),
            external: false,
        }
    }

    /// Opens the destination in a new tab.
    #[must_use]
    pub fn external(mut self, external: bool) -> Self {
        self.external = external;
        self
    }
}

/// Host-owned content and navigation for a reference (RC-MESSAGE-REFERENCE-1.1).
#[derive(Clone, Debug, PartialEq)]
pub struct MessageReferencePresentation {
    /// Replaces the token label, for example when its target is unavailable.
    pub label: Option<String>,
    /// Shown after the label.
    pub name: Option<String>,
    /// Shown before the label.
    pub icon: Option<Glyph>,
    /// Where the label links.
    pub href: Option<String>,
    /// The label's link opens in a new tab.
    pub external: bool,
    /// `false` keeps the label from linking to `href`, so only the icon links navigate.
    pub label_link: bool,
    /// Icon links after the label, in order: other places to open the record, such as editors.
    pub links: Vec<MessageReferenceLink>,
    /// Neutral supporting text, after the links.
    pub description: Option<String>,
}

impl Default for MessageReferencePresentation {
    fn default() -> Self {
        Self {
            label: None,
            name: None,
            icon: None,
            href: None,
            external: false,
            label_link: true,
            links: Vec::new(),
            description: None,
        }
    }
}

/// The host's lookup of a reference's presentation by its id: `None` shows the label alone.
pub type MessageReferenceResolver<'a> =
    &'a dyn Fn(&MessageReferenceData) -> Option<MessageReferencePresentation>;

/// What [`MessageReference::show`] reports.
#[derive(Debug)]
pub struct MessageReferenceResponse {
    /// The chip.
    pub response: Response,
    /// The destination of the link followed this frame, the label's or an icon's.
    pub opened: Option<String>,
    /// The remove button was pressed.
    pub removed: bool,
}

/// A message reference alone: its host content, links and remove action, framed as
/// `.ui-message-reference` (RC-MESSAGE-REFERENCE-1).
#[must_use = "show it with `.show(ui)`"]
pub struct MessageReference<'a> {
    label: &'a str,
    presentation: MessageReferencePresentation,
    removable: bool,
}

impl<'a> MessageReference<'a> {
    /// A reference labelled `label`, with no host content.
    pub fn new(label: &'a str) -> Self {
        Self {
            label,
            presentation: MessageReferencePresentation::default(),
            removable: false,
        }
    }

    /// The host's content and navigation.
    pub fn presentation(mut self, presentation: MessageReferencePresentation) -> Self {
        self.presentation = presentation;
        self
    }

    /// Shows a remove button, which [`MessageReferenceResponse::removed`] reports.
    pub fn removable(mut self, removable: bool) -> Self {
        self.removable = removable;
        self
    }

    /// Draws the reference.
    pub fn show(self, ui: &mut Ui) -> MessageReferenceResponse {
        let theme = Theme::of(ui);
        let tokens = theme.tokens;
        let size = tokens.font_size;
        let id = ui.next_auto_id();
        let label = self.presentation.label.as_deref().unwrap_or(self.label);
        let base = TextFormat::simple(theme.font(size, Weight::Regular), theme.text());
        // .ui-message-reference { padding: 0.125em 0.375em; border: 1px field-border;
        //   border-radius: radius; background: field-fill; gap: 0.25em;
        //   margin-block: calc(-0.125em - 1px) }
        // The chip takes one line of text, like a word: its padding and border reach into the
        // line's spacing, so it keeps a wrapped row of words at their height and baseline.
        let pad = vec2((size * 0.375).round() + 1.0, (size * 0.125).round() + 1.0);
        let gap = size * 0.25;
        let mut chip = ChipLayout::default();
        chip.append(&theme, &base, label, &self.presentation, true, &mut 0);
        let galley = ui.fonts_mut(|fonts| fonts.layout_job(chip.job));
        let row = galley.size().y;
        let remove = if self.removable { gap + row } else { 0.0 };
        let (rect, response) = ui.allocate_exact_size(
            vec2(pad.x * 2.0 + galley.size().x + remove, row),
            Sense::hover(),
        );
        ui.painter().rect(
            rect.expand2(vec2(0.0, pad.y)),
            rusty_theme::radius(tokens.radius),
            tokens.field_fill.color(),
            Stroke::new(1.0, tokens.field_border.color()),
            StrokeKind::Inside,
        );
        let origin = pos2(rect.min.x + pad.x, rect.min.y);
        let text_right = origin.x + galley.size().x;
        let opened = interact_chip(ui, &theme, &galley, origin, &chip.links, &chip.icons, id);
        ui.painter().galley(origin, galley, theme.text());
        // The remove button is as tall as the line too.
        let removed = self.removable && {
            let name = crate::strings::remove_item(self.label);
            let button = Rect::from_min_size(pos2(text_right + gap, rect.min.y), vec2(row, row));
            ui.put(button, Button::icon(Glyph::XMark, name).size(Size::Xs))
                .clicked()
        };
        let text = chip_text(label, &self.presentation);
        crate::common::access::info_labeled(&response, Role::Group, true, &text);
        MessageReferenceResponse {
            response,
            opened,
            removed,
        }
    }
}

/// The text a chip reads as: its label and name, then its description, as ui-components' copied
/// and accessible text.
pub(crate) fn chip_text(label: &str, presentation: &MessageReferencePresentation) -> String {
    let mut text = label.to_owned();
    for part in [&presentation.name, &presentation.description]
        .into_iter()
        .flatten()
    {
        text.push(' ');
        text.push_str(part);
    }
    text
}

/// An icon in a chip's text: the character after its reserved room, its glyph and its link.
#[derive(Clone, Debug)]
pub(crate) struct ChipIcon {
    pub(crate) char: usize,
    pub(crate) width: f32,
    pub(crate) glyph: Glyph,
    pub(crate) link: Option<MessageReferenceLink>,
}

/// A tinted chip's extent in a galley: its characters, the room before the first, and its tint,
/// painted as one pill behind its words and icons.
#[derive(Clone, Debug)]
pub(crate) struct ChipSpan {
    pub(crate) chars: std::ops::Range<usize>,
    pub(crate) lead: f32,
    pub(crate) fill: Color32,
}

/// A chip laid out as text: its job, its label link, its icons and its pill.
#[derive(Default)]
pub(crate) struct ChipLayout {
    pub(crate) job: LayoutJob,
    pub(crate) links: Vec<InlineLink>,
    pub(crate) icons: Vec<ChipIcon>,
    pub(crate) spans: Vec<ChipSpan>,
}

impl ChipLayout {
    /// Appends a reference's chip in `base`'s face: its icon, its label and name (a link when
    /// `interactive` and the label links), its icon links when `interactive`, then its
    /// description. `chars` counts the job's characters and moves past the chip.
    pub(crate) fn append(
        &mut self,
        theme: &Theme,
        base: &TextFormat,
        label: &str,
        presentation: &MessageReferencePresentation,
        interactive: bool,
        chars: &mut usize,
    ) {
        let size = base.font_id.size;
        let gap = size * 0.25;
        let fill = base.background;
        let tinted = fill != Color32::TRANSPARENT;
        // A tinted chip draws its pill once behind all its runs, so the icons' room is tinted too,
        // with room for the pill's padding either side so it keeps clear of the words around it.
        let mut plain = base.clone();
        plain.background = Color32::TRANSPARENT;
        plain.background_margin = Margin::ZERO;
        let base = &plain;
        if tinted {
            self.pad(base, chars);
        }
        let first = *chars;
        if let Some(icon) = presentation.icon {
            self.room(base, size, icon, None, chars);
        }
        let mut title = label.to_owned();
        if let Some(name) = &presentation.name {
            title.push(' ');
            title.push_str(name);
        }
        let start = *chars;
        let href = presentation
            .href
            .as_ref()
            .filter(|_| interactive && presentation.label_link);
        let mut format = base.clone();
        if href.is_some() {
            format.color = theme.accent_ink();
            format.underline = Stroke::new(1.0, format.color);
        }
        if presentation.icon.is_some() {
            self.job.append(&title, gap, format);
        } else {
            self.job.append(&title, 0.0, format);
        }
        *chars += title.chars().count();
        if let Some(href) = href {
            self.links.push(InlineLink {
                chars: start..*chars,
                href: href.clone(),
                text: title.clone(),
            });
        }
        if interactive {
            for link in &presentation.links {
                // A small icon button: 1.5em square, `gap` from the text before it.
                self.room(
                    base,
                    size * 1.5 + gap * 0.5,
                    link.icon,
                    Some(link.clone()),
                    chars,
                );
            }
        }
        if let Some(description) = &presentation.description {
            let mut muted = base.clone();
            muted.color = theme.muted();
            let text = format!(" {description}");
            *chars += text.chars().count();
            self.job.append(&text, 0.0, muted);
        }
        if tinted {
            self.spans.push(ChipSpan {
                chars: first..*chars,
                lead: if presentation.icon.is_some() {
                    size
                } else {
                    0.0
                },
                fill,
            });
            self.pad(base, chars);
        }
    }

    /// Room for a pill's padding: `.ui-chat-parts__token { padding: 0 4px }`.
    fn pad(&mut self, base: &TextFormat, chars: &mut usize) {
        self.job.append(HIDDEN, PILL_PAD, hidden(base));
        *chars += 1;
    }

    /// Reserves `width` before a hidden character for an icon.
    fn room(
        &mut self,
        base: &TextFormat,
        width: f32,
        glyph: Glyph,
        link: Option<MessageReferenceLink>,
        chars: &mut usize,
    ) {
        self.icons.push(ChipIcon {
            char: *chars,
            width,
            glyph,
            link,
        });
        self.job.append(HIDDEN, width, hidden(base));
        *chars += 1;
    }
}

/// `.ui-chat-parts__token { padding: 0 4px }`.
const PILL_PAD: f32 = 4.0;

/// The character holding an icon's room or a pill's padding: a no-break space, so a line never
/// wraps between a chip's icons, which would leave a room's position at the end of one row and
/// its icon at the start of the next.
const HIDDEN: &str = "\u{a0}";

/// A character too small to see or to take room, keeping the line's height and background.
fn hidden(base: &TextFormat) -> TextFormat {
    let mut format = base.clone();
    format.font_id = FontId::new(0.01, base.font_id.family.clone());
    format.color = Color32::TRANSPARENT;
    format.underline = Stroke::NONE;
    format
}

/// Paints the pills of tinted chips behind a galley drawn at `origin`: one rounded run per row,
/// with the 4 px padding at either end (`.ui-chat-parts__token { padding: 0 4px }`).
pub(crate) fn paint_spans(
    ui: &Ui,
    theme: &Theme,
    galley: &Galley,
    origin: Pos2,
    spans: &[ChipSpan],
) {
    let corner = rusty_theme::radius(theme.tokens.radius_sm);
    for span in spans {
        let rows = crate::inline_links::link_rects(galley, &span.chars);
        for (index, row) in rows.into_iter().enumerate() {
            let mut row = row.translate(origin.to_vec2());
            if index == 0 {
                row.min.x -= span.lead;
            }
            // The end's padding is the room before the next character, inside the row already.
            row.min.x -= PILL_PAD;
            ui.painter().rect_filled(row, corner, span.fill);
        }
    }
}

/// The room before a chip icon's character in a galley drawn at `origin`.
pub(crate) fn icon_rect(galley: &Galley, origin: Pos2, icon: &ChipIcon) -> Rect {
    let at = galley.pos_from_cursor(CCursor::new(icon.char));
    let left = at.min.x - icon.width;
    Rect::from_min_max(pos2(left, at.min.y), pos2(at.min.x, at.max.y)).translate(origin.to_vec2())
}

/// Draws a chip's icons over its galley at `origin` and makes its label link and icon links
/// clickable; follows the link clicked this frame through `open_url` and answers it.
pub(crate) fn interact_chip(
    ui: &mut Ui,
    theme: &Theme,
    galley: &Galley,
    origin: Pos2,
    links: &[InlineLink],
    icons: &[ChipIcon],
    id: Id,
) -> Option<String> {
    let mut opened = None;
    if let Some(index) =
        crate::inline_links::interact_links(ui, theme, galley, origin, links, id, |_| true)
    {
        let href = links[index].href.clone();
        open(ui, &href, false);
        opened = Some(href);
    }
    if let Some(href) = paint_icons(ui, theme, galley, origin, icons, id) {
        opened = Some(href);
    }
    opened
}

/// Paints a chip's icons and runs its icon links; answers the destination followed.
pub(crate) fn paint_icons(
    ui: &mut Ui,
    theme: &Theme,
    galley: &Galley,
    origin: Pos2,
    icons: &[ChipIcon],
    id: Id,
) -> Option<String> {
    let em = theme.tokens.font_size;
    let mut opened = None;
    for (index, icon) in icons.iter().enumerate() {
        let room = icon_rect(galley, origin, icon);
        let Some(link) = &icon.link else {
            let glyph = Rect::from_center_size(room.center(), vec2(em, em));
            icon.glyph.paint(ui.painter(), glyph, theme.muted());
            continue;
        };
        // .ui-button[data-size='xs'][data-variant='ghost'], icon-only, after the gap.
        let side = room.height().min(em * 1.5);
        let button = Rect::from_center_size(
            pos2(room.right() - side / 2.0, room.center().y),
            vec2(side, side),
        );
        let response = ui
            .interact(button, id.with(("reference-link", index)), Sense::click())
            .on_hover_cursor(CursorIcon::PointingHand);
        let name = link.label.clone();
        response.widget_info(|| WidgetInfo::labeled(Role::Link, true, &name));
        let corner = rusty_theme::radius(theme.tokens.radius_sm);
        if response.is_pointer_button_down_on() {
            ui.painter().rect_filled(button, corner, theme.pressed());
        } else if response.hovered() {
            ui.painter().rect_filled(button, corner, theme.hover());
        }
        let glyph = Rect::from_center_size(button.center(), vec2(em, em));
        icon.glyph.paint(ui.painter(), glyph, theme.text());
        if focus_visible(&response) {
            paint_focus_inset(ui.painter(), button, corner, theme);
        }
        if response.clicked() {
            open(ui, &link.href, link.external);
            opened = Some(link.href.clone());
        }
        crate::tooltip(response, link.label.clone());
    }
    opened
}

/// Follows `href` through egui's `open_url`.
fn open(ui: &Ui, href: &str, external: bool) {
    let absolute = href.starts_with("http://") || href.starts_with("https://");
    ui.ctx().open_url(OpenUrl {
        url: href.to_owned(),
        new_tab: external || absolute,
    });
}
