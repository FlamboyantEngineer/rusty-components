//! Neutral message references (`specs/MESSAGE-REFERENCE.md`): a record's chip with the host's
//! content, an optional link, icon links after the label and a remove action, after
//! ui-components' `MessageReference` (UIC-MESSAGE-COMPOSER-10).
//!
//! The chip is one run of laid-out text, so Chat draws it in the flow of a message as this widget
//! draws it alone: the icons sit in room reserved between the words and the links are areas over
//! the text.

use egui::{
    Color32, CornerRadius, CursorIcon, FontId, Galley, Id, Margin, Pos2, Rect, Response, Sense,
    Stroke, StrokeKind, Ui, Vec2, WidgetInfo,
    accesskit::Role,
    epaint::text::{CharIndex, cursor::CCursor},
    pos2,
    text::{LayoutJob, TextFormat},
    vec2,
};
use rusty_theme::{Theme, Weight};

use crate::common::access::Describe as _;
use crate::common::memory;
use crate::{
    Button, Glyph, Size,
    common::{focus_visible, paint_focus_inset, setters},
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
    /// The destination, opened through egui's `open_url` when it has a scheme, or in a web page.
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
    /// Puts `links` in a menu instead of icon buttons: this text names the menu, such as
    /// "Open in…" or "View in…". It opens from a small button after the label and as the
    /// reference's context menu (RC-MESSAGE-REFERENCE-1.7).
    pub links_menu: Option<String>,
    /// Boxed as a chip, or inline as words (RC-MESSAGE-REFERENCE-1.6).
    pub variant: MessageReferenceVariant,
    /// Neutral supporting text, after the links.
    pub description: Option<String>,
}

/// How a reference draws in text (ui-components' `variant`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum MessageReferenceVariant {
    /// Boxed: a pill in a message, a framed chip alone. The default.
    #[default]
    Chip,
    /// No box, the label in the medium weight and the icon links at the text's size, so it takes
    /// a word's room.
    Inline,
    /// An ordinary link in the text: no box, icons or buttons; a click, Enter or a secondary click
    /// on it opens the menu of its links (RC-MESSAGE-REFERENCE-1.8).
    Link,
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
            links_menu: None,
            variant: MessageReferenceVariant::Chip,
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

    setters! {
        /// The host's content and navigation.
        presentation(presentation: MessageReferencePresentation) = presentation;
        /// Shows a remove button, which [`MessageReferenceResponse::removed`] reports.
        removable(removable: bool) = removable;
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
        let inline = self.presentation.variant != MessageReferenceVariant::Chip;
        let pad = if inline {
            Vec2::ZERO
        } else {
            vec2((size * 0.375).round() + 1.0, (size * 0.125).round() + 1.0)
        };
        let gap = size * 0.25;
        let mut chip = ChipLayout::default();
        chip.append(&theme, &base, label, &self.presentation, true, &mut 0);
        let galley = ui.fonts_mut(|fonts| fonts.layout_job(std::mem::take(&mut chip.job)));
        let row = galley.size().y;
        // A link reference reads as words: it keeps no room for a remove button.
        let removable =
            self.removable && self.presentation.variant != MessageReferenceVariant::Link;
        let remove = if removable { gap + row } else { 0.0 };
        let (rect, response) = ui.allocate_exact_size(
            vec2(pad.x * 2.0 + galley.size().x + remove, row),
            Sense::hover(),
        );
        if !inline {
            ui.painter().rect(
                rect.expand2(vec2(0.0, pad.y)),
                rusty_theme::radius(tokens.radius),
                tokens.field_fill.color(),
                Stroke::new(1.0, tokens.field_border.color()),
                StrokeKind::Inside,
            );
        }
        let origin = pos2(rect.min.x + pad.x, rect.min.y);
        let text_right = origin.x + galley.size().x;
        let opened = interact_chip(ui, &theme, &galley, origin, &chip, id);
        ui.painter().galley(origin, galley, theme.text());
        // The remove button is as tall as the line too.
        let removed = removable && {
            let name = crate::strings::remove_item(self.label);
            let button = Rect::from_min_size(pos2(text_right + gap, rect.min.y), vec2(row, row));
            // In a child of its own: what follows keeps its distance from the chip.
            ui.new_child(egui::UiBuilder::new().max_rect(button))
                .add_sized(
                    button.size(),
                    Button::icon(Glyph::XMark, name).size(Size::Xs),
                )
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

/// What of a chip takes room in its text: its words, icon and links, and how it draws.
pub(crate) fn chip_room(
    label: &str,
    presentation: &MessageReferencePresentation,
) -> impl std::hash::Hash + use<> {
    (
        chip_text(label, presentation),
        presentation.icon.is_some(),
        presentation.links.len(),
        presentation.links_menu.is_some(),
        presentation.variant,
    )
}

/// An icon in a chip's text: the character after its reserved room, its button's side, its glyph
/// and what pressing it does.
#[derive(Clone, Debug)]
pub(crate) struct ChipIcon {
    pub(crate) char: usize,
    pub(crate) width: f32,
    pub(crate) side: f32,
    pub(crate) glyph: Glyph,
    pub(crate) action: ChipAction,
}

/// What a chip icon does.
#[derive(Clone, Debug)]
pub(crate) enum ChipAction {
    /// Nothing: the record's own icon.
    None,
    /// Follows one icon link.
    Link(MessageReferenceLink),
    /// Opens the links menu named `label`.
    Menu {
        label: String,
        links: Vec<MessageReferenceLink>,
    },
}

/// A chip's links menu over its text: a secondary click on `chars` opens it, and a primary click
/// or Enter too when the reference is a link (RC-MESSAGE-REFERENCE-1.7, 1.8).
#[derive(Clone, Debug)]
pub(crate) struct ChipMenu {
    pub(crate) label: String,
    pub(crate) links: Vec<MessageReferenceLink>,
    pub(crate) chars: std::ops::Range<usize>,
    /// The text is a link that opens the menu: it takes focus and names itself `text`.
    pub(crate) link: Option<String>,
}

/// A tinted chip's extent in a galley: its characters, the room before the first, and its tint,
/// painted as one pill behind its words and icons.
#[derive(Clone, Debug)]
pub(crate) struct ChipSpan {
    pub(crate) chars: std::ops::Range<usize>,
    pub(crate) lead: f32,
    pub(crate) fill: Color32,
}

/// A chip laid out as text: its job, its label link, its icons, its menus and its pill.
#[derive(Default)]
pub(crate) struct ChipLayout {
    pub(crate) job: LayoutJob,
    pub(crate) links: Vec<InlineLink>,
    pub(crate) icons: Vec<ChipIcon>,
    pub(crate) menus: Vec<ChipMenu>,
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
        if presentation.variant == MessageReferenceVariant::Link {
            self.append_link(theme, base, label, presentation, interactive, chars);
            return;
        }
        let size = base.font_id.size;
        let gap = size * 0.25;
        let fill = base.background;
        let inline = presentation.variant == MessageReferenceVariant::Inline;
        // An inline reference draws no pill.
        let tinted = fill != Color32::TRANSPARENT && !inline;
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
            self.room(base, (size, size), icon, ChipAction::None, chars);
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
        if inline {
            // Without a box the label stands out from the words around it by its weight.
            format.font_id = theme.font(size, Weight::Medium);
        }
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
                title: None,
                shows_address: true,
            });
        }
        // A small icon button, `gap` from the text before it: 1.5em square, or 1.25em inline.
        let button = if inline { size * 1.25 } else { size * 1.5 };
        let room = (button + gap * 0.5, button);
        let menu = presentation
            .links_menu
            .as_ref()
            .filter(|_| interactive && !presentation.links.is_empty());
        if let Some(label) = menu {
            let action = ChipAction::Menu {
                label: label.clone(),
                links: presentation.links.clone(),
            };
            self.room(base, room, Glyph::ChevronDown, action, chars);
        } else if interactive {
            for link in &presentation.links {
                self.room(base, room, link.icon, ChipAction::Link(link.clone()), chars);
            }
        }
        self.description(theme, base, presentation, chars);
        if let Some(label) = menu {
            self.menus.push(ChipMenu {
                label: label.clone(),
                links: presentation.links.clone(),
                chars: first..*chars,
                link: None,
            });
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

    /// A `Link` reference: its label and name as an ordinary link in `base`'s face, with no box,
    /// icon or button, then its description. With links (when `interactive`) the text opens their
    /// menu, named by `links_menu` or the text; without, it links to `href` as a label link does.
    fn append_link(
        &mut self,
        theme: &Theme,
        base: &TextFormat,
        label: &str,
        presentation: &MessageReferencePresentation,
        interactive: bool,
        chars: &mut usize,
    ) {
        let mut plain = base.clone();
        plain.background = Color32::TRANSPARENT;
        plain.background_margin = Margin::ZERO;
        let mut title = label.to_owned();
        if let Some(name) = &presentation.name {
            title.push(' ');
            title.push_str(name);
        }
        let has_menu = interactive && !presentation.links.is_empty();
        let href = presentation
            .href
            .as_ref()
            .filter(|_| interactive && !has_menu && presentation.label_link);
        let mut format = plain.clone();
        if has_menu || href.is_some() {
            // The theme's link style: `.ui-link { color: accent-ink; text-decoration: underline }`.
            // A menu link draws its underline itself, row by row, so a row that ends inside it
            // keeps the underline off its trailing space (`link_underlines`).
            format.color = theme.accent_ink();
            if !has_menu {
                format.underline = Stroke::new(1.0, format.color);
            }
        }
        let start = *chars;
        self.job.append(&title, 0.0, format);
        *chars += title.chars().count();
        if let Some(href) = href {
            self.links.push(InlineLink {
                chars: start..*chars,
                href: href.clone(),
                text: title.clone(),
                title: None,
                shows_address: true,
            });
        }
        self.description(theme, &plain, presentation, chars);
        if has_menu {
            self.menus.push(ChipMenu {
                label: presentation
                    .links_menu
                    .clone()
                    .unwrap_or_else(|| title.clone()),
                links: presentation.links.clone(),
                chars: start..*chars,
                link: Some(title),
            });
        }
    }

    /// The description after a space, in the muted color.
    fn description(
        &mut self,
        theme: &Theme,
        base: &TextFormat,
        presentation: &MessageReferencePresentation,
        chars: &mut usize,
    ) {
        if let Some(description) = &presentation.description {
            let mut muted = base.clone();
            muted.color = theme.muted();
            let text = format!(" {description}");
            *chars += text.chars().count();
            self.job.append(&text, 0.0, muted);
        }
    }

    /// Room for a pill's padding: `.ui-chat-parts__token { padding: 0 4px }`.
    fn pad(&mut self, base: &TextFormat, chars: &mut usize) {
        self.job.append(HIDDEN, PILL_PAD, hidden(base));
        *chars += 1;
    }

    /// Reserves `width` before a hidden character for an icon whose button is `side` square.
    fn room(
        &mut self,
        base: &TextFormat,
        (width, side): (f32, f32),
        glyph: Glyph,
        action: ChipAction,
        chars: &mut usize,
    ) {
        self.icons.push(ChipIcon {
            char: *chars,
            width,
            side,
            glyph,
            action,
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
        let rows = crate::token_text::text_rects(galley, &span.chars);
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
/// clickable; follows the link clicked this frame (see [`open`]) and answers it.
pub(crate) fn interact_chip(
    ui: &mut Ui,
    theme: &Theme,
    galley: &Galley,
    origin: Pos2,
    chip: &ChipLayout,
    id: Id,
) -> Option<String> {
    let ChipLayout {
        links,
        icons,
        menus,
        ..
    } = chip;
    // Under the links, so they keep their own presses.
    let mut opened = chip_context_menus(ui, theme, galley, origin, menus, id);
    if let Some(index) =
        crate::inline_links::interact_links(ui, theme, galley, origin, links, id, |_| true)
    {
        let href = links
            .get(index)
            .map(|link| link.href.clone())
            .unwrap_or_default();
        open(ui, &href, false);
        opened = Some(href);
    }
    if let Some(href) = paint_icons(ui, theme, galley, origin, icons, id) {
        opened = Some(href);
    }
    opened
}

/// Makes each chip's links menu open over its text: a secondary click opens it at the pointer,
/// and on a link reference a primary click and Enter too. Call it before the chip's links take
/// their presses. Answers the destination followed.
pub(crate) fn chip_context_menus(
    ui: &Ui,
    theme: &Theme,
    galley: &Galley,
    origin: Pos2,
    menus: &[ChipMenu],
    id: Id,
) -> Option<String> {
    let mut opened = None;
    for (index, menu) in menus.iter().enumerate() {
        if menu.link.is_some() {
            let stroke = Stroke::new(1.0, theme.accent_ink());
            for (left, right, y) in link_underlines(galley, &menu.chars) {
                let at = origin.to_vec2();
                ui.painter()
                    .hline(left + at.x..=right + at.x, y + at.y, stroke);
            }
        }
        for (row, rect) in crate::token_text::text_rects(galley, &menu.chars)
            .into_iter()
            .enumerate()
        {
            let rect = rect.translate(origin.to_vec2());
            // A link reference takes focus once, on its first row, and reads as a link there.
            let sense = crate::common::stop_sense(menu.link.is_some() && row == 0);
            let mut area = ui.interact(rect, id.with(("reference-menu-area", index, row)), sense);
            if let Some(text) = &menu.link {
                area = area.on_hover_cursor(CursorIcon::PointingHand);
                if row == 0 {
                    area.describe(&|| WidgetInfo::labeled(Role::Link, true, text));
                    if focus_visible(&area) {
                        paint_focus_inset(ui.painter(), rect, CornerRadius::ZERO, theme);
                    }
                }
            }
            // A secondary click on the chip's label link or icons opens the menu too, at the
            // pointer, as `Popup::context_menu` does for the area alone.
            let place = crate::common::layer::on_screen(ui.ctx(), ui.layer_id(), rect);
            let secondary = ui.input(|input| {
                input.pointer.secondary_clicked()
                    && input
                        .pointer
                        .interact_pos()
                        .is_some_and(|at| place.contains(at))
            });
            // A click is a press released without a drag: dragging across the text opens nothing.
            let open = if secondary || (menu.link.is_some() && area.clicked()) {
                Some(egui::containers::SetOpenCommand::Bool(true))
            } else if area.clicked() {
                Some(egui::containers::SetOpenCommand::Bool(false))
            } else {
                None
            };
            // At the pointer, as a context menu opens; below the row when a key opened it.
            let at_key = area.id.with("menu-at");
            if matches!(open, Some(egui::containers::SetOpenCommand::Bool(true))) {
                let pointer = ui.input(|input| input.pointer.interact_pos());
                let at = pointer
                    .filter(|at| place.contains(*at))
                    .unwrap_or(place.left_bottom());
                memory::store(ui.ctx(), at_key, at);
            }
            let at = memory::load::<Pos2>(ui.ctx(), at_key).unwrap_or(place.left_bottom());
            let popup = egui::Popup::menu(&area).at_position(at).open_memory(open);
            if let Some(Some(href)) = crate::menu::show_menu_closing(
                ui,
                crate::menu::Trigger::target(&area),
                popup,
                (Size::Md, 180.0),
                egui::PopupCloseBehavior::CloseOnClick,
                |items| link_items(items, &menu.label, &menu.links),
            ) {
                opened = Some(href);
            }
        }
    }
    opened
}

/// Where a link's underline runs on each row it takes, as `(left, right, y)` in the galley: under
/// its glyphs, at the font's bottom as egui underlines, without the spaces that end a row.
fn link_underlines(galley: &Galley, chars: &std::ops::Range<usize>) -> Vec<(f32, f32, f32)> {
    let text: Vec<char> = galley.job.text.chars().collect();
    let mut lines = Vec::new();
    let mut row_start = 0;
    for row in &galley.rows {
        let count = row.char_count_excluding_newline().0;
        let from = chars.start.max(row_start);
        let mut to = chars.end.min(row_start + count);
        while to > from && text.get(to - 1).is_some_and(|c| c.is_whitespace()) {
            to -= 1;
        }
        if from < to
            && let Some(glyph) = row.glyphs.get(from - row_start)
        {
            let left = row.pos.x + row.x_offset(CharIndex(from - row_start));
            let right = row.pos.x + row.x_offset(CharIndex(to - row_start));
            lines.push((left, right, row.pos.y + glyph.font_rect().bottom()));
        }
        row_start += row.char_count_including_newline().0;
    }
    lines
}

/// The links menu's rows: each link's glyph and label; answers the destination chosen.
fn link_items(
    menu: &mut crate::Menu<'_>,
    label: &str,
    links: &[MessageReferenceLink],
) -> Option<String> {
    menu.section(label);
    let mut chosen = None;
    for link in links {
        if menu
            .add(crate::MenuItem::new(link.label.as_str()).glyph(link.icon))
            .clicked()
        {
            open(menu.ui(), &link.href, link.external);
            chosen = Some(link.href.clone());
        }
    }
    chosen
}

/// Paints a chip's icons and runs its icon links and links menu; answers the destination
/// followed.
pub(crate) fn paint_icons(
    ui: &Ui,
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
        let (name, menu) = match &icon.action {
            ChipAction::None => {
                let glyph = Rect::from_center_size(room.center(), vec2(em, em));
                icon.glyph.paint(ui.painter(), glyph, theme.muted());
                continue;
            }
            ChipAction::Link(link) => (link.label.clone(), None),
            ChipAction::Menu { label, links, .. } => (label.clone(), Some((label, links))),
        };
        // .ui-button[data-size='xs'][data-variant='ghost'], icon-only, after the gap.
        let side = room.height().min(icon.side);
        let button = Rect::from_center_size(
            pos2(room.right() - side / 2.0, room.center().y),
            vec2(side, side),
        );
        let response = crate::common::press::button(ui, button, id.with(("reference-link", index)))
            .on_hover_cursor(CursorIcon::PointingHand);
        let role = if menu.is_some() {
            Role::Button
        } else {
            Role::Link
        };
        response.describe(&|| WidgetInfo::labeled(role, true, &name));
        let corner = rusty_theme::radius(theme.tokens.radius_sm);
        let open_menu = menu.is_some() && egui::Popup::is_id_open(ui.ctx(), menu_id(&response));
        if response.is_pointer_button_down_on() || open_menu {
            ui.painter().rect_filled(button, corner, theme.pressed());
        } else if response.hovered() {
            ui.painter().rect_filled(button, corner, theme.hover());
        }
        let glyph_side = em.min(side);
        let glyph = Rect::from_center_size(button.center(), vec2(glyph_side, glyph_side));
        icon.glyph.paint(ui.painter(), glyph, theme.text());
        if focus_visible(&response) {
            paint_focus_inset(ui.painter(), button, corner, theme);
        }
        match (&icon.action, menu) {
            (ChipAction::Link(link), _) if response.clicked() => {
                open(ui, &link.href, link.external);
                opened = Some(link.href.clone());
            }
            (_, Some((label, links))) => {
                let popup = egui::Popup::menu(&response).id(menu_id(&response));
                if let Some(Some(href)) = crate::menu::show_menu_closing(
                    ui,
                    crate::menu::Trigger::new(&response),
                    popup,
                    (Size::Sm, 180.0),
                    egui::PopupCloseBehavior::CloseOnClick,
                    |menu| link_items(menu, label, links),
                ) {
                    opened = Some(href);
                }
            }
            _ => {}
        }
        crate::tooltip(response, name);
    }
    opened
}

/// The links menu of a chip's menu button.
fn menu_id(button: &Response) -> Id {
    button.id.with("links-menu")
}

/// Follows `href` as any link of a host (RC-LINK-1.3), unless nothing here resolves it: outside a
/// web page a relative address is only answered, for the host to follow
/// (RC-MESSAGE-REFERENCE-1.2).
fn open(ui: &Ui, href: &str, external: bool) {
    // One of the host's own schemes is only answered too (RC-LINK-3.1).
    let hosts = || crate::link_rules::LinkRules::of(ui).hosts(href);
    if !crate::safe_url::resolves(href) || hosts() {
        // The host may still follow it itself (RC-LINK-2.1).
        crate::host_links::take(ui.ctx(), href);
        return;
    }
    let new_tab = external || crate::safe_url::leaves_page(href);
    crate::common::press::open_link(ui.ctx(), href, new_tab);
}
