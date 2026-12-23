//! Chat sources: the sources an answer drew on, collapsed behind a trigger that counts them, and
//! the numbered citation markers that cite one of them with a preview card
//! (`specs/CHAT-SOURCES.md`).

use egui::{
    Align2, Frame, Margin, Pos2, Rect, Response, RichText, Sense, Ui, Vec2, accesskit::Role, vec2,
};
use rusty_theme::{Theme, Weight};

use crate::{
    Glyph, HoverCard, Link,
    common::{focus_visible, paint_focus_halo},
    safe_url::{DEFAULT_URL_SCHEMES, is_openable_url, leaves_page},
    strings,
};

/// One source an answer drew on.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[cfg_attr(feature = "persistence", derive(serde::Serialize, serde::Deserialize))]
pub struct ChatSource {
    /// Identifies it, so a streamed source with the same id replaces it.
    pub id: Option<String>,
    /// Its title.
    pub title: String,
    /// Where it is; only a safe URL becomes a link.
    pub url: Option<String>,
    /// The site's name; else the host of an absolute URL without `www.`.
    pub site_name: Option<String>,
    /// A passage from it.
    pub snippet: Option<String>,
}

impl ChatSource {
    /// A source titled `title`.
    pub fn new(title: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            ..Self::default()
        }
    }

    /// Its id, so a streamed source with the same id replaces it.
    #[must_use]
    pub fn id(mut self, id: impl Into<String>) -> Self {
        self.id = Some(id.into());
        self
    }

    /// The source at `url`.
    #[must_use]
    pub fn url(mut self, url: impl Into<String>) -> Self {
        self.url = Some(url.into());
        self
    }

    /// The site's name.
    #[must_use]
    pub fn site_name(mut self, name: impl Into<String>) -> Self {
        self.site_name = Some(name.into());
        self
    }

    /// A passage from the source.
    #[must_use]
    pub fn snippet(mut self, snippet: impl Into<String>) -> Self {
        self.snippet = Some(snippet.into());
        self
    }

    /// The URL when it is safe to open (RC-CHAT-SOURCES-1.2).
    fn safe_url(&self) -> Option<&str> {
        self.url
            .as_deref()
            .filter(|url| !url.is_empty() && is_openable_url(url, &DEFAULT_URL_SCHEMES))
    }

    /// The site: its name, else the host of an absolute URL without `www.`.
    fn site(&self) -> Option<String> {
        if let Some(name) = self.site_name.as_deref().filter(|name| !name.is_empty()) {
            return Some(name.to_owned());
        }
        let url = self.url.as_deref()?;
        let rest = url
            .strip_prefix("https://")
            .or_else(|| url.strip_prefix("http://"))?;
        let host = rest
            .split(['/', '?', '#'])
            .next()
            .filter(|host| !host.is_empty())?;
        let host = host.rsplit_once('@').map_or(host, |(_, host)| host);
        Some(host.strip_prefix("www.").unwrap_or(host).to_owned())
    }
}

/// The title (a link when the URL is safe), the site and the snippet, as a list item and a
/// citation's card show them.
fn summary(ui: &mut Ui, source: &ChatSource) {
    let theme = Theme::of(ui);
    let tokens = theme.tokens;
    ui.spacing_mut().item_spacing.y = 2.0;
    match source.safe_url() {
        Some(url) => {
            ui.add(Link::new(source.title.as_str()).url(url));
        }
        None => {
            ui.add(
                egui::Label::new(
                    RichText::new(&source.title)
                        .font(theme.font(tokens.font_size_md, Weight::Medium))
                        .color(theme.text()),
                )
                .wrap(),
            );
        }
    }
    if let Some(site) = source.site() {
        ui.label(
            RichText::new(site)
                .font(theme.font(tokens.font_size_sm, Weight::Regular))
                .color(theme.muted()),
        );
    }
    if let Some(snippet) = source.snippet.as_deref().filter(|text| !text.is_empty()) {
        // -webkit-line-clamp: 2
        let mut job = egui::text::LayoutJob::single_section(
            snippet.to_owned(),
            egui::TextFormat::simple(
                theme.font(tokens.font_size_sm, Weight::Regular),
                theme.text(),
            ),
        );
        job.wrap = egui::text::TextWrapping {
            max_width: ui.available_width(),
            max_rows: 2,
            break_anywhere: false,
            overflow_character: Some('\u{2026}'),
        };
        let galley = ui.fonts_mut(|fonts| fonts.layout_job(job));
        let (rect, response) = ui.allocate_exact_size(galley.size(), Sense::hover());
        ui.painter().galley(rect.min, galley, theme.text());
        let text = snippet.to_owned();
        crate::common::access::info_labeled(&response, Role::Label, true, &text);
    }
}

/// What the sources list did this frame.
#[derive(Debug)]
pub struct ChatSourcesResponse {
    /// The trigger button.
    pub trigger: Response,
    /// Whether the list shows.
    pub expanded: bool,
    /// The state the reader asked for this frame.
    pub toggled: Option<bool>,
}

/// The sources an answer drew on: a "Sources (n)" trigger over a numbered list, collapsed until
/// the reader opens it (RC-CHAT-SOURCES-1).
#[must_use = "show it with `.show(ui)`"]
pub struct ChatSources<'a> {
    id_salt: egui::IdSalt,
    sources: &'a [ChatSource],
    start: usize,
    choice: Option<&'a mut bool>,
    default_expanded: bool,
}

impl<'a> ChatSources<'a> {
    /// The list of `sources`; `id_salt` tells lists apart.
    pub fn new(id_salt: impl std::hash::Hash + std::fmt::Debug, sources: &'a [ChatSource]) -> Self {
        Self {
            id_salt: egui::IdSalt::new(id_salt),
            sources,
            start: 1,
            choice: None,
            default_expanded: false,
        }
    }

    /// The first item's number, so numbering continues across several lists of one message.
    pub fn start(mut self, start: usize) -> Self {
        self.start = start.max(1);
        self
    }

    /// Starts open.
    pub fn default_expanded(mut self, expanded: bool) -> Self {
        self.default_expanded = expanded;
        self
    }

    /// Holds whether it is open with the caller.
    pub fn expanded(mut self, expanded: &'a mut bool) -> Self {
        self.choice = Some(expanded);
        self
    }

    /// Draws the trigger and, while open, the list.
    pub fn show(self, ui: &mut Ui) -> ChatSourcesResponse {
        crate::common::upright(ui, |ui| self.show_upright(ui))
    }

    /// [`Self::show`] in a layout that runs down from the top left.
    fn show_upright(self, ui: &mut Ui) -> ChatSourcesResponse {
        let theme = Theme::of(ui);
        let tokens = theme.tokens;
        let id = ui.make_persistent_id(("chat-sources", &self.id_salt));
        let mut own: bool = ui
            .data(|data| data.get_temp(id))
            .unwrap_or(self.default_expanded);
        let held = self.choice.is_some();
        let open: &mut bool = match self.choice {
            Some(choice) => choice,
            None => &mut own,
        };
        let label = strings::chat_sources_label(self.sources.len());
        // .ui-chat-sources__trigger { padding: 2px 6px; margin-inline-start: -6px;
        //   min-height: control-height-xs; gap: 4px; small medium muted }
        let font = theme.font(tokens.font_size_sm, Weight::Medium);
        let text = crate::common::galley(ui, label.as_str(), font);
        let icon = tokens.icon_size_md;
        let size = vec2(
            6.0 + text.size().x + 4.0 + icon + 6.0,
            tokens.control_height_xs.max(text.size().y + 4.0),
        );
        let origin = ui.cursor().min - vec2(6.0, 0.0);
        let rect = Rect::from_min_size(origin, size);
        let trigger = ui.interact(rect, id.with("trigger"), Sense::click());
        let hot = trigger.hovered();
        let painter = ui.painter();
        if hot {
            let fill = if trigger.is_pointer_button_down_on() {
                theme.pressed()
            } else {
                theme.hover()
            };
            painter.rect_filled(rect, rusty_theme::radius(tokens.radius_sm), fill);
        }
        let color = if hot { theme.text() } else { theme.muted() };
        let text_width = text.size().x;
        painter.galley(
            Pos2::new(rect.min.x + 6.0, rect.center().y - text.size().y / 2.0),
            text,
            color,
        );
        let chevron = if *open {
            Glyph::ChevronDown
        } else {
            Glyph::ChevronRight
        };
        chevron.paint(
            painter,
            Rect::from_center_size(
                Pos2::new(
                    rect.min.x + 6.0 + text_width + 4.0 + icon / 2.0,
                    rect.center().y,
                ),
                Vec2::splat(icon),
            ),
            color,
        );
        if focus_visible(&trigger) {
            paint_focus_halo(painter, rect, rusty_theme::radius(tokens.radius_sm), &theme);
        }
        ui.allocate_rect(
            Rect::from_min_max(rect.min + vec2(6.0, 0.0), rect.max),
            Sense::hover(),
        );
        let mut toggled = None;
        if trigger.clicked() {
            *open = !*open;
            toggled = Some(*open);
        }
        let expanded = *open;
        crate::common::access::info_labeled(&trigger, Role::Button, true, &label);
        ui.ctx()
            .accesskit_node_builder(trigger.id, |node| node.set_expanded(expanded));
        // `.ui-chat-sources__panel { transition: height var(--ref-duration) ease }`: the panel
        // opens and closes smoothly (RC-CHAT-SOURCES-1.4).
        crate::motion::reveal(ui, id.with("panel"), expanded, tokens.duration, |ui| {
            // .ui-chat-sources__panel::before { height: 6px }
            ui.add_space(6.0);
            let list = ui
                .scope(|ui| {
                    // .ui-chat-sources__list { gap: 8px; padding-inline-start: 1.6em }
                    ui.spacing_mut().item_spacing.y = 8.0;
                    let indent = 1.6 * tokens.font_size_md;
                    for (offset, source) in self.sources.iter().enumerate() {
                        let number = self.start + offset;
                        let item = ui.horizontal_top(|ui| {
                            let (marker, _) =
                                ui.allocate_exact_size(vec2(indent, 18.0), Sense::hover());
                            ui.painter().text(
                                Pos2::new(marker.max.x - 6.0, marker.min.y + 2.0),
                                Align2::RIGHT_TOP,
                                format!("{number}."),
                                theme.font(tokens.font_size_sm, Weight::Regular),
                                theme.muted(),
                            );
                            ui.vertical(|ui| summary(ui, source));
                        });
                        let name = source.title.clone();
                        crate::common::access::info_labeled(
                            &item.response,
                            Role::ListItem,
                            true,
                            &name,
                        );
                    }
                })
                .response;
            crate::common::access::info_labeled(&list, Role::List, true, &label);
        });
        if !held {
            ui.data_mut(|data| data.insert_temp(id, own));
        }
        ChatSourcesResponse {
            trigger,
            expanded,
            toggled,
        }
    }
}

/// An inline numbered marker (`[1]`) that cites a source: a small raised link to it, or a button
/// when it has no safe URL, previewing it in a hover card (RC-CHAT-SOURCES-2).
#[must_use = "add it with `ui.add(citation)`"]
pub struct ChatCitation<'a> {
    index: usize,
    source: &'a ChatSource,
}

impl<'a> ChatCitation<'a> {
    /// Marker `index` (counting from 1) citing `source`.
    pub fn new(index: usize, source: &'a ChatSource) -> Self {
        Self { index, source }
    }
}

impl egui::Widget for ChatCitation<'_> {
    fn ui(self, ui: &mut Ui) -> Response {
        let theme = Theme::of(ui);
        let tokens = theme.tokens;
        // .ui-chat-citation { font-size: 0.75em; vertical-align: super; margin-inline-start: 1px }
        let size = tokens.font_size_md * 0.75;
        let text = format!("[{}]", self.index);
        let galley = crate::common::galley(ui, text.as_str(), theme.font(size, Weight::Medium));
        let line = ui
            .fonts_mut(|fonts| fonts.row_height(&theme.font(tokens.font_size_md, Weight::Regular)));
        let (rect, response) =
            ui.allocate_exact_size(vec2(galley.size().x + 1.0, line), Sense::click());
        let text_rect = Rect::from_min_size(rect.min + vec2(1.0, 0.0), galley.size());
        let color = theme.accent_ink();
        let underline = response.hovered();
        ui.painter().galley(text_rect.min, galley, color);
        if underline {
            ui.painter().hline(
                text_rect.x_range(),
                text_rect.bottom() - 1.0,
                egui::Stroke::new(1.0, color),
            );
        }
        if focus_visible(&response) {
            paint_focus_halo(
                ui.painter(),
                text_rect,
                rusty_theme::radius(tokens.radius_xs),
                &theme,
            );
        }
        citation_card(ui, self.index, self.source, &response)
    }
}

/// Names a citation's trigger, opens its source on a click and previews it in a hover card;
/// a source without a safe URL opens the card on a press instead.
pub(crate) fn citation_card(
    ui: &Ui,
    index: usize,
    source: &ChatSource,
    response: &Response,
) -> Response {
    let name = strings::chat_citation_label(index, &source.title);
    let url = source.safe_url().map(str::to_owned);
    let role = if url.is_some() {
        Role::Link
    } else {
        Role::Button
    };
    crate::common::access::info_labeled(response, role, true, &name);
    let pinned_id = response.id.with("pinned");
    let mut pinned: bool = ui.data(|data| data.get_temp(pinned_id)).unwrap_or(false);
    if response.clicked() {
        match &url {
            Some(url) => ui.ctx().open_url(egui::OpenUrl {
                url: url.clone(),
                new_tab: leaves_page(url),
            }),
            None => pinned = !pinned,
        }
    }
    let card = HoverCard::new("citation")
        .label(source.title.as_str())
        .held(pinned)
        .show(response, |ui| {
            Frame::new().inner_margin(Margin::ZERO).show(ui, |ui| {
                summary(ui, source);
            });
        });
    // A press anywhere but the trigger lets a held card go.
    let pressed_elsewhere = ui.input(|input| input.pointer.any_pressed()) && !response.hovered();
    if !card.open || pressed_elsewhere {
        pinned = false;
    }
    ui.data_mut(|data| data.insert_temp(pinned_id, pinned));
    response
        .clone()
        .on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// A run of text, or the numbers of one citation marker (`[2]`, `[1, 3]`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum CitationPiece<'t> {
    Text(&'t str),
    Marker(Vec<usize>),
}

/// Splits text at its citation markers: `[n]`, or `[n, m]` for several, whose every number is a
/// source between 1 and `count`. Other bracketed numbers stay text (RC-CHAT-SOURCES-3.1).
pub(crate) fn split_citation_markers(text: &str, count: usize) -> Vec<CitationPiece<'_>> {
    let mut pieces = Vec::new();
    let mut from = 0;
    let mut at = 0;
    while let Some(open) = text
        .get(at..)
        .unwrap_or_default()
        .find('[')
        .map(|offset| at + offset)
    {
        match read_marker(text.get(open + 1..).unwrap_or_default()) {
            Some((numbers, length)) => {
                let end = open + 1 + length;
                if numbers.iter().all(|number| (1..=count).contains(number)) {
                    if open > from {
                        pieces.push(CitationPiece::Text(
                            text.get(from..open).unwrap_or_default(),
                        ));
                    }
                    pieces.push(CitationPiece::Marker(numbers));
                    from = end;
                }
                at = end;
            }
            None => at = open + 1,
        }
    }
    if from < text.len() {
        pieces.push(CitationPiece::Text(text.get(from..).unwrap_or_default()));
    }
    pieces
}

/// The numbers of a marker's inside (`1, 3]`) and its length up to and with the `]`.
fn read_marker(rest: &str) -> Option<(Vec<usize>, usize)> {
    let bytes = rest.as_bytes();
    let mut numbers = Vec::new();
    let mut at = 0;
    loop {
        let start = at;
        while at < bytes.len() && bytes[at].is_ascii_digit() && at - start < 5 {
            at += 1;
        }
        let digits = at - start;
        if digits == 0 || digits > 4 {
            return None;
        }
        numbers.push(rest.get(start..at).unwrap_or_default().parse().ok()?);
        while at < bytes.len() && matches!(bytes[at], b' ' | b'\t') {
            at += 1;
        }
        match bytes.get(at) {
            Some(b']') => return Some((numbers, at + 1)),
            Some(b',') => {
                at += 1;
                while at < bytes.len() && matches!(bytes[at], b' ' | b'\t') {
                    at += 1;
                }
            }
            _ => return None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{CitationPiece, split_citation_markers};

    // RC-CHAT-SOURCES-3.1
    #[test]
    fn splits_known_markers_only() {
        assert_eq!(
            split_citation_markers("A [1] and [2, 3]. Not [9] or [12345] or [x].", 3),
            vec![
                CitationPiece::Text("A "),
                CitationPiece::Marker(vec![1]),
                CitationPiece::Text(" and "),
                CitationPiece::Marker(vec![2, 3]),
                CitationPiece::Text(". Not [9] or [12345] or [x]."),
            ]
        );
        assert_eq!(
            split_citation_markers("[[1]]", 1),
            vec![
                CitationPiece::Text("["),
                CitationPiece::Marker(vec![1]),
                CitationPiece::Text("]"),
            ]
        );
        assert_eq!(
            split_citation_markers("[1]", 0),
            vec![CitationPiece::Text("[1]")]
        );
    }
}
