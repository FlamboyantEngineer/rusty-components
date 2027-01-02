//! Markdown: CommonMark with tables, task lists and strikethrough, read into a plain tree and
//! drawn as prose (`specs/MARKDOWN.md`, after ui-components' `Markdown`).

mod extents;
mod headings;
#[cfg(feature = "math")]
mod math;
mod parse;

use std::{borrow::Cow, hash::Hash, sync::Arc};

use egui::{
    Align, CornerRadius, Id, IdSalt, Layout, OpenUrl, Rect, Response, Sense, Stroke, Ui, UiBuilder,
    WidgetInfo,
    accesskit::Role,
    pos2,
    text::{LayoutJob, TextFormat},
    vec2,
};
use rusty_theme::{Theme, Weight};

use extents::draw_run;
pub(crate) use headings::document_plain_text;
use headings::prefix_heading_ids;
pub use headings::{list_markdown_headings, markdown_plain_text};
#[cfg(feature = "math")]
pub(crate) use math::{MarkdownMath, TokenMath, math_tokens};
use parse::parse_markdown_with;
pub use parse::{
    MarkdownAlign, MarkdownBlock, MarkdownDocument, MarkdownInline, MarkdownList, MarkdownListItem,
    MarkdownTable, parse_markdown,
};

use crate::choice::{CheckMark, paint_checkbox_mark};
use crate::common::access::{accesskit_node, widget_info};
use crate::common::part::str_part;
use crate::common::touch::drag_sense;
use crate::common::{access::Describe as _, setters};
use crate::common::{focus_visible, paint_focus_inset};
use crate::prose_table::{CellAt, Part, TableCells};
use crate::sideways_scroll::scroll_area;
use crate::text_match::{TextMatchQuery, mark_job, published_query};
use crate::{
    ChatSource, ColumnAlign, Image, MessageReferenceResolver, MessageToken, ProseColumn, ProseRow,
    ProseTable, Separator, TokenKind,
    chat_parts::resolve_reference,
    chat_sources::{CitationPiece, citation_card, split_citation_markers},
    chat_text_tokens::{
        TokenMarker, TokenPiece, list_text_tokens, restore_token_labels, split_token_markers,
        token_format, token_label, write_token_source,
    },
    common::memory::{self, memo},
    inline_links::{InlineLink, interact_links_with},
    link_rules::LinkRules,
    message_reference::{
        ChipIcon, ChipLayout, ChipMenu, ChipSpan, MessageReferencePresentation, chip_context_menus,
        chip_room, paint_icons, paint_spans,
    },
    safe_url::{DEFAULT_URL_SCHEMES, is_openable_url, is_safe_url, leaves_page},
    web_links::link_addresses,
};

/// How images show (`images`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum MarkupImagePolicy {
    /// Each image loads from its source.
    #[default]
    Show,
    /// No image loads: each is a link to its source, named by its text.
    Link,
}

/// What a Markdown widget draws: text it parses (and keeps while the text stays the same), or a
/// document parsed already.
#[derive(Clone, Copy, Debug)]
pub enum MarkdownSource<'a> {
    /// Markdown text.
    Text(&'a str),
    /// A document [`parse_markdown`] returned: read and copied when it changes, which reads all
    /// of it each frame to tell.
    Document(&'a MarkdownDocument),
    /// A document [`parse_markdown`] returned, shared: drawn as it is, without reading it to tell
    /// whether it changed.
    Shared(&'a Arc<MarkdownDocument>),
}

impl<'a> From<&'a str> for MarkdownSource<'a> {
    fn from(text: &'a str) -> Self {
        Self::Text(text)
    }
}

impl<'a> From<&'a String> for MarkdownSource<'a> {
    fn from(text: &'a String) -> Self {
        Self::Text(text)
    }
}

impl<'a> From<&'a MarkdownDocument> for MarkdownSource<'a> {
    fn from(document: &'a MarkdownDocument) -> Self {
        Self::Document(document)
    }
}

impl<'a> From<&'a Arc<MarkdownDocument>> for MarkdownSource<'a> {
    fn from(document: &'a Arc<MarkdownDocument>) -> Self {
        Self::Shared(document)
    }
}

/// Draws a block in place of the widget's own drawing (`renderNode`, for blocks): answers
/// whether it drew it. Callers highlight code, draw diagrams or resolve images with it.
pub type MarkdownRenderBlock<'r> = &'r mut dyn FnMut(&mut Ui, &MarkdownBlock) -> bool;

/// What [`Markdown::show`] reports.
#[derive(Debug)]
pub struct MarkdownResponse {
    /// The document.
    pub response: Response,
    /// The parsed document, for an outline ([`list_markdown_headings`]). Its headings' ids carry
    /// the [`Markdown::heading_id_prefix`], so list them with an empty prefix.
    pub document: Arc<MarkdownDocument>,
    /// The destination of the link, or the citation's source, clicked this frame. Links to another place open through
    /// egui's `open_url`; a `#fragment` naming one of the document's headings scrolls to it.
    /// Outside a web page a relative address is only reported here, for the host to resolve.
    pub clicked_link: Option<String>,
}

/// Markdown drawn as prose, as ui-components' `Markdown` (RC-MARKDOWN-2).
#[must_use = "show it with `.show(ui)`"]
pub struct Markdown<'a> {
    source: MarkdownSource<'a>,
    id_salt: IdSalt,
    heading_id_prefix: String,
    images: MarkupImagePolicy,
    render_block: Option<MarkdownRenderBlock<'a>>,
    citations: &'a [ChatSource],
    tokens: &'a [MessageToken],
    references: Option<MessageReferenceResolver<'a>>,
    small: bool,
    link_schemes: &'a [&'a str],
    web_links: bool,
    line_breaks: bool,
    #[cfg(feature = "math")]
    math: MarkdownMath<'a>,
}

/// What a Markdown widget keeps between frames, in temp memory.
#[derive(Clone, Default)]
struct State {
    /// A heading to scroll to once drawn, by its id.
    scroll_to: Option<String>,
}

/// How deep the drawing follows nested blocks (`maxMarkupDepth`).
const MAX_DEPTH: usize = 256;

/// Text styles of the inline run being laid out.
#[derive(Clone, Copy, Default)]
struct InlineStyle {
    italic: bool,
    strong: bool,
    strike: bool,
    link: bool,
}

/// What the drawing of a document shares.
struct Context<'c, 'r> {
    theme: &'c Theme,
    /// The size of its text, and a line's height in it.
    size: f32,
    line: f32,
    document: &'c Arc<MarkdownDocument>,
    id: Id,
    images: MarkupImagePolicy,
    line_breaks: bool,
    render_block: Option<&'c mut MarkdownRenderBlock<'r>>,
    scroll_to: Option<String>,
    clicked: Option<String>,
    /// The destination of a chip's icon link followed this frame, which opened it already.
    followed: Option<String>,
    citations: &'c [ChatSource],
    /// The pills of the source's token markers: their text and kind, by position.
    pills: Vec<(String, TokenKind)>,
    /// The opening of the source's token markers.
    marker: TokenMarker,
    /// The host's presentation of each pill that is a record reference, by position.
    chips: Vec<Option<(String, MessageReferencePresentation)>>,
    /// The math among the pills.
    #[cfg(feature = "math")]
    math: MarkdownMath<'r>,
    /// How many lists are around what draws.
    lists: usize,
    /// The query a search around the document published, whose hits its text marks
    /// (RC-MARKDOWN-2.21).
    query: Option<TextMatchQuery>,
    /// A counter that keys the links, images and tables in drawing order.
    next: usize,
    /// Counts the links and other focusable parts drawn or left out so far.
    stops: usize,
}

impl Context<'_, '_> {
    fn key(&mut self) -> Id {
        self.next += 1;
        self.id.with(self.next)
    }

    /// Whether each of the math tokens is typeset by now: its source stands in for it until then.
    #[cfg(feature = "math")]
    fn typeset_math(&self, ui: &Ui) -> Vec<bool> {
        let tokens = self.math.tokens.iter().enumerate();
        tokens
            .filter_map(|(index, token)| Some((index, token.as_ref()?)))
            .map(|(index, token)| {
                let id = self.id.with(("math", index));
                math::typeset(ui, id, token, self.math.renderer).is_some()
            })
            .collect()
    }
}

impl<'a> Markdown<'a> {
    /// Draws `source`; `id_salt` tells documents apart.
    pub fn new(
        id_salt: impl Hash + std::fmt::Debug,
        source: impl Into<MarkdownSource<'a>>,
    ) -> Self {
        Self {
            source: source.into(),
            id_salt: IdSalt::new(id_salt),
            heading_id_prefix: String::new(),
            images: MarkupImagePolicy::Show,
            render_block: None,
            citations: &[],
            tokens: &[],
            references: None,
            small: false,
            link_schemes: &[],
            web_links: false,
            line_breaks: false,
            #[cfg(feature = "math")]
            math: MarkdownMath::default(),
        }
    }

    /// Draws it as the small print beside a control: 12 px text on 15 px lines.
    #[cfg(feature = "conversation")]
    pub(crate) fn small(mut self) -> Self {
        self.small = true;
        self
    }

    /// Typesets the tokens among [`Markdown::tokens`] that stand for math, by the tokens' order
    /// (RC-MARKDOWN-2.16).
    #[cfg(feature = "math")]
    pub(crate) fn math(mut self, math: MarkdownMath<'a>) -> Self {
        self.math = math;
        self
    }

    setters! {
        /// Draws the reference tokens among [`Markdown::tokens`] as record chips with what `resolve`
        /// returns, in the flow of the text (RC-MARKDOWN-2.15, RC-CHAT-PARTS-2.4).
        references(resolve: MessageReferenceResolver<'a>) = Some(resolve);
        /// Draws `tokens`, byte ranges of a text source, as pills (RC-MARKDOWN-2.15,
        /// RC-CHAT-PARTS-2.3).
        tokens(tokens: &'a [MessageToken]) = tokens;
        /// Prefixes the headings' ids in [`MarkdownResponse::document`], so two documents of a page
        /// keep theirs apart. A link of the document scrolls to a heading by `#slug` or by its
        /// prefixed id (RC-MARKDOWN-2.2).
        heading_id_prefix(prefix: impl Into<String>) = prefix.into();
        /// How images show (RC-MARKDOWN-2.14).
        images(images: MarkupImagePolicy) = images;
        /// Draws the `[n]` markers in its text as citations of `sources`, the first source being
        /// `[1]`, as ui-components' `createCitationOverride` (RC-CHAT-SOURCES-3). Markers of unknown
        /// numbers, in code or in a link stay text.
        citations(sources: &'a [ChatSource]) = sources;
        /// Links the host's own `schemes` too, such as `["item"]` for `[Item 12](item:12)`: a
        /// followed one is only reported in `clicked_link` and never opened (RC-LINK-3.1).
        /// `javascript`, `vbscript`, `data` and `file` stay refused.
        link_schemes(schemes: &'a [&'a str]) = schemes;
        /// Makes each web address written as plain text in a text source a link to it
        /// (RC-MARKDOWN-2.22), leaving links, code, math and HTML as written; off by default.
        web_links(web_links: bool) = web_links;
        /// Draws every line break of a paragraph as one, as the reader typed it, where Markdown
        /// makes a single one a space (RC-MARKDOWN-2.24); off by default.
        line_breaks(line_breaks: bool) = line_breaks;
        /// Draws blocks in place of the widget's own drawing (RC-MARKDOWN-2.8).
        render_block(render: MarkdownRenderBlock<'a>) = Some(render);
    }

    /// Draws the document.
    pub fn show(self, ui: &mut Ui) -> MarkdownResponse {
        crate::common::upright(ui, |ui| {
            LinkRules::new(self.link_schemes, self.web_links).within(ui, |ui| self.show_upright(ui))
        })
    }

    /// [`Self::show`] in a layout that runs down from the top left.
    fn show_upright(mut self, ui: &mut Ui) -> MarkdownResponse {
        crate::install_color_emoji(ui.ctx());
        let rules = LinkRules::of(ui);
        let theme = Theme::of(ui);
        let id = ui.make_persistent_id(("rusty-markdown", &self.id_salt));
        // The tokens of a text, in the order their markers number them.
        let listed = match self.source {
            MarkdownSource::Text(text) => list_text_tokens(text, self.tokens),
            MarkdownSource::Document(_) | MarkdownSource::Shared(_) => Vec::new(),
        };
        let document = self.document(ui, id, &listed, &rules);
        let mut state: State = memory::load(ui.ctx(), id).unwrap_or_default();
        let marker = match self.source {
            MarkdownSource::Text(text) if !listed.is_empty() => TokenMarker::of(text),
            MarkdownSource::Text(_) | MarkdownSource::Document(_) | MarkdownSource::Shared(_) => {
                TokenMarker::of("")
            }
        };
        let pills = listed
            .iter()
            .map(|token| (token_label(token), token.kind))
            .collect();
        let chips = self.chips(&listed, &rules);
        let (size, line) = if self.small {
            (theme.tokens.font_size_sm, 1.25)
        } else {
            (theme.tokens.font_size, 1.6)
        };
        let mut context = Context {
            theme: &theme,
            size,
            line,
            document: &document,
            id,
            images: self.images,
            line_breaks: self.line_breaks,
            render_block: self.render_block.as_mut(),
            scroll_to: state.scroll_to.take(),
            clicked: None,
            followed: None,
            citations: self.citations,
            pills,
            marker,
            chips,
            #[cfg(feature = "math")]
            math: self.math,
            lists: 0,
            query: published_query(ui.ctx()),
            next: 0,
            stops: 0,
        };
        let inner = ui.scope_builder(
            UiBuilder::new().layout(Layout::top_down(Align::Min)),
            |ui| {
                ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
                if !crate::conversation::in_bubble(ui) {
                    ui.set_min_width(ui.available_width());
                }
                draw_blocks(ui, &mut context, &document.children, false, 0);
            },
        );
        let clicked = context.clicked.take();
        let followed = context.followed.take();
        let mut scroll_to = context.scroll_to.take();
        if let Some(href) = &clicked {
            if let Some(heading) = href
                .strip_prefix('#')
                .and_then(|fragment| heading_named(&document, &self.heading_id_prefix, fragment))
            {
                scroll_to = Some(heading);
                ui.ctx().request_repaint();
            } else if !crate::host_links::take(ui.ctx(), href)
                && !rules.hosts(href)
                && is_openable_url(href, &DEFAULT_URL_SCHEMES)
            {
                ui.ctx().open_url(OpenUrl {
                    url: href.clone(),
                    new_tab: leaves_page(href),
                });
            }
        }
        if scroll_to.is_some() || state.scroll_to.is_some() {
            state.scroll_to = scroll_to;
            memory::store(ui.ctx(), id, state);
        }
        MarkdownResponse {
            response: inner.response,
            document,
            clicked_link: clicked.or(followed),
        }
    }

    /// The listed tokens' chips: the label a record reference shows and its presentation, when
    /// the host gives one.
    fn chips(
        &self,
        listed: &[&MessageToken],
        rules: &LinkRules,
    ) -> Vec<Option<(String, MessageReferencePresentation)>> {
        listed
            .iter()
            .map(|token| {
                let presentation = resolve_reference(self.references, token, rules)?;
                let label = presentation.label.clone().unwrap_or(token.label.clone());
                Some((label, presentation))
            })
            .collect()
    }

    /// The parsed document with its headings' ids prefixed, kept in the shared memo while the
    /// text and its tokens (or the caller's document) and the prefix stay the same, and freed
    /// once the widget is no longer drawn.
    fn document(
        &self,
        ui: &Ui,
        id: Id,
        listed: &[&MessageToken],
        rules: &LinkRules,
    ) -> Arc<MarkdownDocument> {
        let prefix = self.heading_id_prefix.as_str();
        let prefixed = |mut document: MarkdownDocument| {
            prefix_heading_ids(&mut document, prefix);
            Arc::new(document)
        };
        let id = id.with("document");
        let kept = |document: &MarkdownDocument| {
            memo(ui.ctx(), id, &(1, document, prefix), || {
                prefixed(document.clone())
            })
        };
        match self.source {
            MarkdownSource::Text(text) => {
                memo(ui.ctx(), id, &(0, text, self.tokens, prefix, rules), || {
                    let linked = |source: &str| -> String {
                        if rules.web {
                            link_addresses(source).into_owned()
                        } else {
                            source.to_owned()
                        }
                    };
                    prefixed(if listed.is_empty() {
                        parse_markdown_with(&linked(text), rules, &str::to_owned)
                    } else {
                        // An address, a title and an image's text hold no pills: there a token
                        // is as the source writes it.
                        let written: Vec<String> = listed
                            .iter()
                            .map(|token| str_part(text, token.range.clone()).to_owned())
                            .collect();
                        let marker = TokenMarker::of(text);
                        parse_markdown_with(
                            &linked(&write_token_source(text, listed, &marker)),
                            rules,
                            &|literal| restore_token_labels(literal, &written, &marker),
                        )
                    })
                })
            }
            MarkdownSource::Shared(document) if prefix.is_empty() => Arc::clone(document),
            MarkdownSource::Shared(document) => kept(document),
            MarkdownSource::Document(document) => kept(document),
        }
    }
}

/// The id of the heading a fragment names, as written or percent-decoded once, with the
/// document's prefix or without it.
fn heading_named(document: &MarkdownDocument, prefix: &str, fragment: &str) -> Option<String> {
    let decoded = percent_decode(fragment);
    let headings = list_markdown_headings(document, "");
    let find = |named: &dyn Fn(&str) -> bool| {
        headings
            .iter()
            .find(|heading| named(&heading.id))
            .map(|heading| heading.id.clone())
    };
    // The document's own links are written without the prefix its host adds.
    find(&|id| {
        id.strip_prefix(prefix)
            .is_some_and(|slug| slug == fragment || slug == decoded)
    })
    .or_else(|| find(&|id| id == fragment || id == decoded))
}

/// `%XX` escapes decoded once, as UTF-8; a malformed escape is left as written.
fn percent_decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while let Some(&byte) = bytes.get(index) {
        if byte == b'%'
            && let Some(hex) = text.get(index + 1..index + 3)
            && let Ok(byte) = u8::from_str_radix(hex, 16)
        {
            out.push(byte);
            index += 3;
            continue;
        }
        out.push(byte);
        index += 1;
    }
    String::from_utf8(out).unwrap_or_else(|_| text.to_owned())
}

/// The space above a block (`margin-top`, collapsed with the previous block's `margin-bottom`).
fn block_margins(size: f32, block: &MarkdownBlock, tight: bool) -> (f32, f32) {
    match block {
        // `margin: 1.2em 0 0.5em`, in the heading's own size.
        MarkdownBlock::Heading { level, .. } => {
            let em = size * heading_scale(*level);
            (1.2 * em, 0.5 * em)
        }
        MarkdownBlock::Paragraph(_) if tight => (0.0, 0.0),
        // `margin: 0 0 0.75em`.
        MarkdownBlock::Paragraph(_) | MarkdownBlock::Blockquote(_) | MarkdownBlock::List(_) => {
            (0.0, 0.75 * size)
        }
        // `.ui-markdown__code-block { margin: 0 0 0.75em }`, table `margin-block: 8px`, separator
        // `margin-block: 1em`.
        MarkdownBlock::CodeBlock { .. } => (0.0, 0.75 * size),
        MarkdownBlock::Table(_) => (8.0, 8.0),
        MarkdownBlock::ThematicBreak => (size, size),
    }
}

/// `h1 { font-size: 1.6em }`, `h2 1.3em`, `h3 1.1em`, the rest 1em.
fn heading_scale(level: u8) -> f32 {
    match level {
        1 => 1.6,
        2 => 1.3,
        3 => 1.1,
        _ => 1.0,
    }
}

/// Draws blocks top-down with collapsed margins, none above the first or below the last.
fn draw_blocks(
    ui: &mut Ui,
    context: &mut Context<'_, '_>,
    blocks: &[MarkdownBlock],
    tight: bool,
    depth: usize,
) {
    if depth > MAX_DEPTH {
        return;
    }
    let size = context.size;
    let gap = |index: usize| {
        let margins = |at: Option<usize>| {
            at.and_then(|at| blocks.get(at))
                .map_or((0.0, 0.0), |block| block_margins(size, block, tight))
        };
        let (_, above) = margins(index.checked_sub(1));
        let (below, _) = margins(Some(index));
        f32::max(above, below)
    };
    draw_run(
        ui,
        context,
        (blocks.len(), depth == 0),
        &gap,
        &mut |ui, context, index| {
            if let Some(block) = blocks.get(index) {
                draw_block(ui, context, block, depth);
            }
        },
    );
}

fn draw_block(ui: &mut Ui, context: &mut Context<'_, '_>, block: &MarkdownBlock, depth: usize) {
    if let Some(render) = context.render_block.as_mut()
        && render(ui, block)
    {
        // The host's drawing may hold controls.
        context.stops += 1;
        return;
    }
    let theme = context.theme;
    match block {
        MarkdownBlock::Heading {
            level,
            id,
            children,
        } => {
            let size = context.size * heading_scale(*level);
            let base = InlineStyle {
                strong: true,
                ..InlineStyle::default()
            };
            let (response, text) = draw_inlines(ui, context, children, size, 1.25, base);
            // The words' own node holds the letters a screen reader reads one by one.
            let node = text.unwrap_or_else(|| response.clone());
            // The label is built only when the accessibility tree asks for it.
            node.describe(&|| {
                let label = words(children, &context.pills, &context.marker);
                WidgetInfo::labeled(Role::Heading, true, label)
            });
            let level = usize::from(*level);
            accesskit_node(ui.ctx(), node.id, &mut |node| {
                crate::common::access::set_level(node, level);
            });
            if context.scroll_to.as_deref() == Some(id.as_str()) {
                ui.scroll_to_rect(response.rect, Some(Align::Min));
                context.scroll_to = None;
            }
        }
        MarkdownBlock::Paragraph(children) => {
            let (response, text) = draw_inlines(
                ui,
                context,
                children,
                context.size,
                context.line,
                InlineStyle::default(),
            );
            // Assistive technology reads by letter and word in a label, not in a paragraph.
            let role = if text.is_some() {
                Role::Label
            } else {
                Role::Paragraph
            };
            text.unwrap_or(response).describe(&|| {
                let label = words(children, &context.pills, &context.marker).replace('\n', " ");
                WidgetInfo::labeled(role, true, label)
            });
        }
        MarkdownBlock::CodeBlock { text, .. } => draw_code_block(ui, context, text),
        MarkdownBlock::Blockquote(children) => {
            // `padding-inline-start: 12px; border-inline-start: 3px; color: muted`.
            let top = ui.cursor().min.y;
            let left = ui.max_rect().left();
            let width = ui.available_width();
            let mut child = ui.new_child(
                crate::common::column_in(Rect::from_min_size(
                    pos2(left + 15.0, top),
                    vec2((width - 15.0).max(16.0), 1.0e5),
                ))
                .accessibility_role(Role::Blockquote),
            );
            child.spacing_mut().item_spacing = vec2(0.0, 0.0);
            child.style_mut().visuals.override_text_color = Some(theme.muted());
            draw_blocks(&mut child, context, children, false, depth + 1);
            let used = child.min_rect();
            let bottom = used.bottom().max(top);
            crate::common::access::placed_at(ui.ctx(), child.unique_id(), used);
            drop(child);
            ui.painter().rect_filled(
                Rect::from_x_y_ranges(left..=left + 3.0, top..=bottom),
                CornerRadius::ZERO,
                theme.border(),
            );
            ui.allocate_exact_size(vec2(used.right() - left, bottom - top), Sense::hover());
        }
        MarkdownBlock::List(list) => draw_list(ui, context, list, depth),
        MarkdownBlock::Table(table) => draw_table(ui, context, table),
        MarkdownBlock::ThematicBreak => {
            ui.add(Separator::horizontal());
        }
    }
}

/// `.ui-markdown__code-block`: the code on the surface, monospace, scrolling sideways.
fn draw_code_block(ui: &mut Ui, context: &mut Context<'_, '_>, text: &str) {
    let theme = context.theme;
    let tokens = theme.tokens;
    let key = context.key();
    let font = theme.mono(context.size * 0.9);
    let restored = restore_pill_text(text, &context.pills, &context.marker);
    let code = restored.strip_suffix('\n').unwrap_or(&restored);
    let code_info = || {
        let mut info = WidgetInfo::labeled(Role::Code, true, "");
        info.current_text_value = Some(code.to_owned());
        info
    };
    let corner = rusty_theme::radius(tokens.radius);
    let frame = egui::Frame::new()
        .fill(theme.surface())
        .stroke(Stroke::new(1.0, theme.border()))
        .corner_radius(corner)
        // `padding: 10px 12px`.
        .inner_margin(egui::Margin::symmetric(12, 10));
    let shown = frame.show(ui, |ui| {
        ui.set_width(ui.available_width());
        let (response, scroller) = scroll_area(ui, key, |ui| {
            let mut job = LayoutJob::default();
            job.append(
                code,
                0.0,
                TextFormat {
                    font_id: font.clone(),
                    color: theme.text(),
                    line_height: Some(font.size * 1.45 / 0.9 * 0.9),
                    ..TextFormat::default()
                },
            );
            if let Some(query) = &context.query {
                mark_job(theme, &mut job, query);
            }
            let galley = ui.fonts_mut(|fonts| fonts.layout_job(job));
            let (rect, response) = ui.allocate_exact_size(galley.size(), Sense::hover());
            ui.painter().galley(rect.min, galley, theme.text());
            response
        });
        // The box is the code's one node while it scrolls.
        scroller.as_ref().unwrap_or(&response).describe(&code_info);
        scroller
    });
    if let Some(scroller) = shown.inner {
        context.stops += 1;
        if focus_visible(&scroller) {
            paint_focus_inset(ui.painter(), shown.response.rect, corner, theme);
        }
    }
}

/// The room between a task's box and its text.
const TASK_GAP: f32 = 5.0;

/// Draws the box of a task `item` at `mark`: an image of its state, which takes no press.
fn task_box(
    ui: &Ui,
    context: &mut Context<'_, '_>,
    item: &MarkdownListItem,
    mark: Rect,
    checked: bool,
) {
    let response = ui.interact(mark, context.key(), Sense::hover());
    widget_info(&response, &|| {
        let name = match item.children.first() {
            Some(MarkdownBlock::Paragraph(children)) => {
                words(children, &context.pills, &context.marker).replace('\n', " ")
            }
            _ => String::new(),
        };
        WidgetInfo::selected(Role::CheckBox, true, checked, name)
    });
    accesskit_node(
        ui.ctx(),
        response.id,
        &mut egui::accesskit::Node::set_read_only,
    );
    let state = CheckMark {
        checked,
        enabled: true,
        ..CheckMark::default()
    };
    paint_checkbox_mark(ui, mark, state, context.theme);
}

/// A list: each item after its marker (a bullet, its number or a read-only task checkbox) in a
/// `1.5em` gutter (`padding-inline-start: 1.5em`).
fn draw_list(ui: &mut Ui, context: &mut Context<'_, '_>, list: &MarkdownList, depth: usize) {
    let theme = context.theme;
    let size = context.size;
    let gutter = 1.5 * size;
    let left = ui.max_rect().left();
    let width = ui.available_width();
    let top = ui.cursor().min.y;
    let mut list_ui = ui.new_child(
        crate::common::column_in(Rect::from_min_size(pos2(left, top), vec2(width, 1.0e5)))
            .accessibility_role(Role::List),
    );
    list_ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
    // Loose items stand a paragraph's margin apart.
    let gap = |_: usize| {
        if list.tight { 0.0 } else { 0.75 * size }
    };
    let mut draw_item = |list_ui: &mut Ui, context: &mut Context<'_, '_>, index: usize| {
        let Some(item) = list.items.get(index) else {
            return;
        };
        let item_top = list_ui.cursor().min.y;
        let line = context.size * context.line;
        let middle = item_top + line / 2.0;
        let color = running_color(list_ui, theme);
        // The room before the item's text: the gutter, and a numbered task's box after it.
        let mut before = gutter;
        if list.ordered {
            let number = format!("{}.", list.start.saturating_add(index as u64));
            let font = theme.font(context.size, Weight::Regular);
            let galley = list_ui.painter().layout_no_wrap(number, font, color);
            let x = left + gutter - 6.0 - galley.size().x;
            let y = middle - galley.size().y / 2.0;
            list_ui.painter().galley(pos2(x, y), galley, color);
        } else if item.checked.is_none() {
            // A browser's marker: 0.35em across, 1em before the words, at half the height of
            // their small letters.
            let em = context.size;
            let at = pos2(left + gutter - 0.825 * em, middle + 0.08 * em);
            let size = (0.175 * em, 0.35 * em);
            let bullet = crate::common::list_bullet(at, size, context.lists, color);
            list_ui.painter().add(bullet);
        }
        if let Some(checked) = item.checked {
            // `.ui-markdown__task`: a read-only checkbox named by the first paragraph, which wraps
            // beside it as any item's does (RC-MARKDOWN-2.6).
            let edge = theme.tokens.mark_size_md.min(gutter - TASK_GAP);
            let box_left = if list.ordered { left + gutter } else { left };
            if list.ordered {
                before += edge + TASK_GAP;
            }
            let mark = Rect::from_min_size(pos2(box_left, middle - edge / 2.0), vec2(edge, edge));
            task_box(list_ui, context, item, mark, checked);
        }
        let mut item_ui = list_ui.new_child(
            crate::common::column_in(Rect::from_min_size(
                pos2(left + before, item_top),
                vec2((width - before).max(16.0), 1.0e5),
            ))
            .accessibility_role(Role::ListItem),
        );
        item_ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
        context.lists += 1;
        draw_blocks(&mut item_ui, context, &item.children, list.tight, depth + 1);
        context.lists -= 1;
        let used = item_ui.min_rect();
        let bottom = used.bottom().max(item_top + line);
        crate::common::access::placed_at(ui.ctx(), item_ui.unique_id(), used);
        drop(item_ui);
        list_ui.allocate_exact_size(vec2(used.right() - left, bottom - item_top), Sense::hover());
    };
    draw_run(
        &mut list_ui,
        context,
        (list.items.len(), false),
        &gap,
        &mut draw_item,
    );
    let used = list_ui.min_rect();
    let bottom = used.bottom().max(top);
    crate::common::access::placed_at(ui.ctx(), list_ui.unique_id(), used);
    drop(list_ui);
    ui.allocate_exact_size(vec2(used.right() - left, bottom - top), Sense::hover());
}

/// The color of running text in `ui`: a quote's is muted, a bubble's its own.
fn running_color(ui: &Ui, theme: &Theme) -> egui::Color32 {
    let set = ui.style().visuals.override_text_color;
    set.unwrap_or_else(|| theme.text())
}

/// A table through [`ProseTable`], scrolling sideways in its frame. Its cells draw their
/// emphasis, code, links and chips as a paragraph does (RC-MARKDOWN-2.19).
fn draw_table(ui: &mut Ui, context: &mut Context<'_, '_>, table: &MarkdownTable) {
    let key = context.key();
    let columns = table.header.iter().enumerate().map(|(index, cell)| {
        let align = match table.align.get(index).copied().flatten() {
            Some(MarkdownAlign::Center) => ColumnAlign::Center,
            Some(MarkdownAlign::End) => ColumnAlign::End,
            Some(MarkdownAlign::Start) | None => ColumnAlign::Start,
        };
        ProseColumn::new(words(cell, &context.pills, &context.marker)).align(align)
    });
    let rows = table.rows.iter().map(|_| ProseRow::default());
    let prose = ProseTable::new(columns).rows(rows);
    let theme = context.theme;
    let size = theme.tokens.font_size;
    let mut cells = MarkdownCells {
        context,
        table,
        key,
        size,
        // `.ui-markdown { line-height: 1.6 }`.
        line_height: 1.6,
    };
    let ((), scroller) = scroll_area(ui, key, |ui| {
        prose.show_cells(ui, &mut cells);
    });
    if let Some(scroller) = scroller {
        context.stops += 1;
        widget_info(&scroller, &|| {
            let headings: Vec<_> = table
                .header
                .iter()
                .map(|cell| words(cell, &context.pills, &context.marker))
                .collect();
            WidgetInfo::labeled(Role::Group, true, headings.join(", "))
        });
        if focus_visible(&scroller) {
            paint_focus_inset(ui.painter(), scroller.rect, CornerRadius::ZERO, theme);
        }
    }
}

/// A Markdown table's cells, each laid out as a paragraph's text.
struct MarkdownCells<'m, 'c, 'r> {
    context: &'m mut Context<'c, 'r>,
    table: &'m MarkdownTable,
    /// The table's own key, which its cells' links and chips key theirs on.
    key: Id,
    size: f32,
    /// The rows' line height, as a multiple of `size`.
    line_height: f32,
}

impl MarkdownCells<'_, '_, '_> {
    fn nodes(&self, at: CellAt) -> &[MarkdownInline] {
        let cell = match at.part {
            Part::Head => self.table.header.get(at.column),
            Part::Body => self
                .table
                .rows
                .get(at.row)
                .and_then(|row| row.get(at.column)),
            Part::Foot => None,
        };
        cell.map_or(&[], Vec::as_slice)
    }

    /// The cell's text, one run: an image in it is a link to its source and display math stands
    /// in the line (RC-MARKDOWN-2.19).
    fn piece(&self, ui: &Ui, at: CellAt, strong: bool) -> TextPiece {
        let base = InlineStyle {
            strong,
            ..InlineStyle::default()
        };
        let pieces = layout_inlines(
            ui,
            &*self.context,
            self.nodes(at),
            (self.size, self.line_height),
            base,
            true,
        );
        pieces
            .into_iter()
            .find_map(|piece| match piece {
                Piece::Text(piece) => Some(piece),
                Piece::Image { .. } => None,
                #[cfg(feature = "math")]
                Piece::Math(..) => None,
            })
            .unwrap_or_default()
    }
}

impl TableCells for MarkdownCells<'_, '_, '_> {
    #[cfg_attr(
        not(feature = "math"),
        expect(
            unused_variables,
            reason = "only math asks the ui whether it is typeset"
        )
    )]
    fn key(&self, ui: &Ui) -> u64 {
        let context = &*self.context;
        // What the host's resolver and the math's renderer answered so far takes room too.
        let chips: Vec<_> = context
            .chips
            .iter()
            .map(|chip| chip.as_ref().map(|(label, shown)| chip_room(label, shown)))
            .collect();
        #[cfg(feature = "math")]
        let math = context.typeset_math(ui);
        #[cfg(not(feature = "math"))]
        let math = [false; 0];
        egui::util::hash((self.table, &context.pills, chips, math))
    }

    fn plain(&self, at: CellAt) -> String {
        words(self.nodes(at), &self.context.pills, &self.context.marker).replace('\n', " ")
    }

    fn job(&self, ui: &Ui, at: CellAt, strong: bool, wrap: f32) -> LayoutJob {
        let mut job = self.piece(ui, at, strong).job;
        job.wrap.max_width = wrap;
        job
    }

    fn has_stops(&self, ui: &Ui, at: CellAt) -> bool {
        let piece = self.piece(ui, at, false);
        !(piece.links.is_empty() && piece.icons.is_empty() && piece.menus.is_empty())
    }

    fn paint(&mut self, ui: &mut Ui, at: CellAt, galley: Arc<egui::Galley>, origin: egui::Pos2) {
        let strong = at.part == Part::Head;
        let piece = self.piece(ui, at, strong);
        // The cell's own keys, which stay put while other cells scroll out of a long table.
        let next = self.context.next;
        self.context.next = 0;
        let id = self.context.id;
        self.context.id = self.key.with(at);
        let rect = Rect::from_min_size(origin, galley.size());
        let text = selectable_text(ui, self.context.id.with("text"), rect);
        draw_text_piece(ui, self.context, &piece, galley, (origin, &text));
        hide_letters(ui, &text);
        self.context.id = id;
        self.context.next = next;
    }
}

/// A run of laid-out text and what draws over it: links, chip icons, chip menus and pills.
#[derive(Default)]
struct TextPiece {
    job: LayoutJob,
    links: Vec<InlineLink>,
    icons: Vec<ChipIcon>,
    menus: Vec<ChipMenu>,
    spans: Vec<ChipSpan>,
    #[cfg(feature = "math")]
    rooms: Vec<math::MathRoom>,
}

/// Text being laid out, up to the next image or display math.
#[derive(Default)]
struct Run {
    piece: TextPiece,
    /// The characters in it.
    chars: usize,
    /// The links around what comes next, by their index in the piece; none for one in a link.
    open_links: Vec<Option<usize>>,
}

impl Run {
    fn append(&mut self, text: &str, format: TextFormat) {
        self.piece.job.append(text, 0.0, format);
        self.chars += text.chars().count();
        self.extend_link(text);
    }

    /// Takes the characters so far into the open link, whose name `text` continues.
    fn extend_link(&mut self, text: &str) {
        if let Some(Some(index)) = self.open_links.last()
            && let Some(link) = self.piece.links.get_mut(*index)
        {
            link.chars.end = self.chars;
            link.text.push_str(text);
        }
    }

    /// Starts a link, until `open_links` loses it; a link holds no other link.
    fn open_link(&mut self, href: String, title: Option<String>, shows_address: bool) {
        if self.in_link() {
            self.open_links.push(None);
            return;
        }
        self.open_links.push(Some(self.piece.links.len()));
        self.piece.links.push(InlineLink {
            chars: self.chars..self.chars,
            href,
            text: String::new(),
            title,
            shows_address,
        });
    }

    fn in_link(&self) -> bool {
        self.open_links.iter().any(Option::is_some)
    }

    /// Ends the piece, unless it is empty.
    fn flush(&mut self, pieces: &mut Vec<Piece>) {
        if !self.piece.job.text.is_empty() {
            pieces.push(Piece::Text(std::mem::take(&mut self.piece)));
            self.chars = 0;
        }
    }
}

/// One run of inline content: text laid out with its styles, or an image or math drawn on its
/// own line.
enum Piece {
    Text(TextPiece),
    Image {
        src: String,
        alt: String,
    },
    /// Display math, by the id that keeps its state.
    #[cfg(feature = "math")]
    Math(TokenMath, Id),
}

/// Lays inline nodes out and draws them, images between runs of text when they show; answers
/// the block's response and, when it is one run of text, that text's own, whose node holds its
/// letters. The text of several runs is told by the block alone.
fn draw_inlines(
    ui: &mut Ui,
    context: &mut Context<'_, '_>,
    nodes: &[MarkdownInline],
    size: f32,
    line_height: f32,
    base: InlineStyle,
) -> (Response, Option<Response>) {
    let pieces = layout_inlines(ui, context, nodes, (size, line_height), base, false);
    let width = ui.available_width();
    let one_run = pieces.len() == 1;
    let mut own_text = None;
    let mut response = None;
    for piece in pieces {
        match piece {
            Piece::Text(mut piece) => {
                let mut job = std::mem::take(&mut piece.job);
                job.wrap.max_width = width;
                let galley = ui.fonts_mut(|fonts| fonts.layout_job(job));
                let (rect, line) = ui.allocate_exact_size(
                    vec2(
                        galley.size().x.min(width),
                        galley.size().y.max(size * line_height),
                    ),
                    Sense::hover(),
                );
                // Dragging across the text selects it (RC-MARKDOWN-2.20), over the text alone.
                let text =
                    selectable_text(ui, line.id, Rect::from_min_size(rect.min, galley.size()));
                draw_text_piece(ui, context, &piece, galley, (rect.min, &text));
                if one_run {
                    own_text = Some(text);
                } else {
                    hide_letters(ui, &text);
                }
                response = Some(response.map_or(line.clone(), |all: Response| all.union(line)));
            }
            Piece::Image { src, alt } => {
                let key = context.key();
                // The block keeps a response of its own, so naming it as a paragraph leaves the
                // image's name and role be (RC-MARKDOWN-2.14).
                let own = response
                    .take()
                    .unwrap_or_else(|| ui.allocate_exact_size(egui::Vec2::ZERO, Sense::hover()).1);
                let image = Image::new(key, src, alt.clone()).fallback(alt);
                let shown = image.show(ui).response;
                response = Some(own.union(shown));
            }
            #[cfg(feature = "math")]
            Piece::Math(token, id) => {
                // The block keeps a response of its own, so naming it leaves the math's name be.
                let own = response
                    .take()
                    .unwrap_or_else(|| ui.allocate_exact_size(egui::Vec2::ZERO, Sense::hover()).1);
                context.stops += 1;
                let shown = math::draw_display(ui, id, &token, context.math.renderer);
                response = Some(own.union(shown));
            }
        }
    }
    let response = response.unwrap_or_else(|| {
        let (_, empty) = ui.allocate_exact_size(vec2(0.0, size * line_height), Sense::hover());
        empty
    });
    (response, own_text)
}

/// Keeps the node egui writes for selectable `text` out of the tree: another one says its words.
fn hide_letters(ui: &Ui, text: &Response) {
    if ui.style().interaction.selectable_labels {
        accesskit_node(ui.ctx(), text.id, &mut egui::accesskit::Node::set_hidden);
    }
}

/// What text in `rect` senses: the mouse's drags, which select it, while egui's
/// `selectable_labels` is on, else only the pointer over it, so a pressable row around it keeps
/// its presses. A finger's drag scrolls what is behind the text.
fn selectable_text(ui: &Ui, id: egui::Id, rect: Rect) -> Response {
    let sense = if ui.style().interaction.selectable_labels {
        drag_sense(ui)
    } else {
        Sense::hover()
    };
    ui.interact(rect, id.with("selectable"), sense)
}

/// Draws a laid-out run of text at `origin`, with what draws over it: chip washes, links, chip
/// icons and menus and inline math, through egui's label selection, so a drag across it, chips
/// included, selects its text (RC-MARKDOWN-2.20). `text` is the run's response, which senses
/// drags.
fn draw_text_piece(
    ui: &mut Ui,
    context: &mut Context<'_, '_>,
    piece: &TextPiece,
    galley: Arc<egui::Galley>,
    (origin, text): (egui::Pos2, &Response),
) {
    paint_spans(ui, context.theme, &galley, origin, &piece.spans);
    // Under the links, so they keep their own presses.
    let menus_key = context.key();
    if let Some(href) =
        chip_context_menus(ui, context.theme, &galley, origin, &piece.menus, menus_key)
    {
        context.followed = Some(href);
    }
    let key = context.key();
    context.stops += piece.links.len() + piece.icons.len() + piece.menus.len();
    let citations = context.citations;
    let clicked = interact_links_with(
        ui,
        context.theme,
        &galley,
        origin,
        &piece.links,
        key,
        |_| true,
        |ui, index, response| {
            if let Some(number) = piece
                .links
                .get(index)
                .and_then(|link| citation_number(&link.href))
                && let Some(citation) = number.checked_sub(1).and_then(|at| citations.get(at))
            {
                citation_card(ui, number, citation, response);
            }
        },
    );
    if let Some(link) = clicked.and_then(|index| piece.links.get(index)) {
        if let Some(number) = citation_number(&link.href) {
            // Its card opened the source.
            let source = number.checked_sub(1).and_then(|at| citations.get(at));
            if let Some(url) = source.and_then(crate::ChatSource::safe_url) {
                context.followed = Some(url.to_owned());
            }
        } else {
            context.clicked = Some(link.href.clone());
        }
    }
    let icons_key = context.key();
    if let Some(href) = paint_icons(ui, context.theme, &galley, origin, &piece.icons, icons_key) {
        context.followed = Some(href);
    }
    #[cfg(feature = "math")]
    math::paint_rooms(ui, (&galley, origin), &piece.rooms, context.key());
    let color = context.theme.text();
    if ui.style().interaction.selectable_labels {
        // A link under the pointer keeps its hand over the text cursor of the selectable text.
        let link_cursor = ui.ctx().output(|output| output.cursor_icon);
        egui::text_selection::LabelSelectionState::label_text_selection(
            ui,
            text,
            origin,
            galley,
            color,
            Stroke::NONE,
        );
        if link_cursor == egui::CursorIcon::PointingHand {
            ui.set_cursor_icon(link_cursor);
        }
    } else {
        ui.painter().galley(origin, galley, color);
    }
}

/// The words of `nodes`, their pills as the reader sees them.
fn words(nodes: &[MarkdownInline], pills: &[(String, TokenKind)], marker: &TokenMarker) -> String {
    restore_pill_text(markdown_plain_text(nodes), pills, marker).into_owned()
}

/// Text with its token markers written back as the pills' text.
fn restore_pill_text<'t>(
    text: impl Into<Cow<'t, str>>,
    pills: &[(String, TokenKind)],
    marker: &TokenMarker,
) -> Cow<'t, str> {
    let text = text.into();
    if pills.is_empty() {
        return text;
    }
    let labels: Vec<String> = pills.iter().map(|(label, _)| label.clone()).collect();
    Cow::Owned(restore_token_labels(&text, &labels, marker))
}

/// The href that marks a citation link, which only this widget makes: `cite:` and the number.
const CITATION_HREF: &str = "\u{0}cite:";

/// The source number of a citation link's href.
fn citation_number(href: &str) -> Option<usize> {
    href.strip_prefix(CITATION_HREF)?.parse().ok()
}

/// The inline nodes as pieces: a layout job per run of text, with its links, broken at images
/// that show and at display math. With `one_run` nothing breaks it: an image is a link to its
/// source and display math stands in the line.
fn layout_inlines(
    ui: &Ui,
    context: &Context<'_, '_>,
    nodes: &[MarkdownInline],
    (size, line_height): (f32, f32),
    base: InlineStyle,
    one_run: bool,
) -> Vec<Piece> {
    let theme = context.theme;
    let text_color = running_color(ui, theme);
    let mut pieces = Vec::new();
    let mut run = Run::default();
    let format = |style: InlineStyle, code: bool| {
        let font = if code {
            theme.mono(size * 0.9)
        } else if style.strong {
            theme.font(size, Weight::Strong)
        } else {
            theme.font(size, Weight::Regular)
        };
        let color = if style.link {
            theme.accent_ink()
        } else {
            text_color
        };
        TextFormat {
            font_id: font,
            color,
            italics: style.italic,
            line_height: Some(size * line_height),
            // Centered in a row that inline math makes taller; rows without it are unchanged.
            valign: Align::Center,
            background: if code {
                theme.surface()
            } else {
                egui::Color32::TRANSPARENT
            },
            underline: if style.link {
                Stroke::new(1.0, color)
            } else {
                Stroke::NONE
            },
            strikethrough: if style.strike {
                Stroke::new(1.0, color)
            } else {
                Stroke::NONE
            },
            ..TextFormat::default()
        }
    };
    // Walk the tree without recursion: each frame is the rest of a node list and its style.
    let mut stack: Vec<(std::slice::Iter<'_, MarkdownInline>, InlineStyle, bool)> =
        vec![(nodes.iter(), base, false)];
    while let Some((iter, style, _)) = stack.last_mut() {
        let style = *style;
        let Some(node) = iter.next() else {
            if let Some((_, _, true)) = stack.pop() {
                run.open_links.pop();
            }
            continue;
        };
        match node {
            MarkdownInline::Text(text) => {
                let text: Cow<'_, str> = if text.contains('\n') && !context.line_breaks {
                    text.replace('\n', " ").into()
                } else {
                    text.as_str().into()
                };
                let in_link = run.in_link();
                let count = if in_link { 0 } else { context.citations.len() };
                let runs = split_token_markers(&text, context.pills.len(), &context.marker);
                for piece in runs {
                    let text = match piece {
                        TokenPiece::Text(text) => text,
                        TokenPiece::Token(index) => {
                            #[cfg(feature = "math")]
                            if let Some(token) = context.math.of(index) {
                                let id = context.id.with(("math", index));
                                let renderer = context.math.renderer;
                                let typeset = math::typeset(ui, id, token, renderer);
                                match typeset {
                                    Some(_) if token.display && !in_link && !one_run => {
                                        run.flush(&mut pieces);
                                        pieces.push(Piece::Math(token.clone(), id));
                                    }
                                    Some(typeset) => math::append_room(
                                        ui,
                                        id.with("laid"),
                                        (&typeset, token),
                                        &mut run,
                                        &format(style, false),
                                    ),
                                    // `.ui-comment-text__math-source`: the source as written.
                                    None => run.append(
                                        context
                                            .pills
                                            .get(index)
                                            .map(|(source, _)| source.as_str())
                                            .unwrap_or_default(),
                                        format(style, false),
                                    ),
                                }
                                continue;
                            }
                            if let Some(Some((label, presentation))) = context.chips.get(index) {
                                let base =
                                    token_format(theme, TokenKind::Reference, format(style, false));
                                let mut chip = ChipLayout::default();
                                chip.append(
                                    theme,
                                    &base,
                                    label,
                                    presentation,
                                    !in_link,
                                    &mut run.chars,
                                );
                                run.extend_link(&crate::message_reference::chip_text(
                                    label,
                                    presentation,
                                ));
                                for section in &chip.job.sections {
                                    run.piece.job.append(
                                        str_part(
                                            &chip.job.text,
                                            section.byte_range.start.0..section.byte_range.end.0,
                                        ),
                                        section.leading_space,
                                        section.format.clone(),
                                    );
                                }
                                run.piece.links.extend(chip.links);
                                run.piece.icons.extend(chip.icons);
                                run.piece.menus.extend(chip.menus);
                                run.piece.spans.extend(chip.spans);
                                continue;
                            }
                            let Some((label, kind)) = context.pills.get(index) else {
                                continue;
                            };
                            run.append(label, token_format(theme, *kind, format(style, false)));
                            continue;
                        }
                    };
                    for piece in split_citation_markers(text, count) {
                        match piece {
                            CitationPiece::Text(text) => run.append(text, format(style, false)),
                            CitationPiece::Marker(numbers) => {
                                for number in numbers {
                                    // .ui-chat-citation { font-size: 0.75em; vertical-align: super;
                                    //   margin-inline-start: 1px }
                                    let marker = format!("[{number}]");
                                    // Its card says what it cites.
                                    run.open_link(format!("{CITATION_HREF}{number}"), None, false);
                                    let mut cited = format(style, false);
                                    cited.font_id = theme.font(size * 0.75, Weight::Medium);
                                    cited.color = theme.accent_ink();
                                    cited.valign = Align::TOP;
                                    cited.underline = Stroke::NONE;
                                    run.piece.job.append("", 1.0, cited.clone());
                                    run.append(&marker, cited);
                                    run.open_links.pop();
                                }
                            }
                        }
                    }
                }
            }
            MarkdownInline::InlineCode(code) => {
                let code = restore_pill_text(code.as_str(), &context.pills, &context.marker);
                let mut boxed = format(style, true);
                // `.ui-markdown__code { padding: 0.1em 0.35em; border-radius: var(--ref-radius) }`:
                // room beside the code, no part of its text.
                let pad = |ems: f32| (ems * boxed.font_id.size).round() as i8;
                boxed.background_margin = egui::Margin::symmetric(pad(0.35), pad(0.1));
                boxed.background_corner_radius = rusty_theme::radius(theme.tokens.radius);
                boxed.expand_bg = 0.0;
                run.append(&code, boxed);
            }
            MarkdownInline::LineBreak => {
                run.append("\n", format(style, false));
            }
            MarkdownInline::Emphasis(children) => {
                let mut inner = style;
                inner.italic = true;
                stack.push((children.iter(), inner, false));
            }
            MarkdownInline::Strong(children) => {
                let mut inner = style;
                inner.strong = true;
                stack.push((children.iter(), inner, false));
            }
            MarkdownInline::Strikethrough(children) => {
                let mut inner = style;
                inner.strike = true;
                stack.push((children.iter(), inner, false));
            }
            MarkdownInline::Link {
                href,
                title,
                children,
            } => {
                run.open_link(href.clone(), title.clone(), true);
                stack.push((
                    children.iter(),
                    InlineStyle {
                        link: true,
                        ..style
                    },
                    true,
                ));
            }
            MarkdownInline::Image { src, alt, title } => {
                let in_link = run.in_link();
                if context.images == MarkupImagePolicy::Show && !in_link && !one_run {
                    run.flush(&mut pieces);
                    if is_safe_url(src, &["http", "https"]) || !src.contains(':') {
                        pieces.push(Piece::Image {
                            src: src.clone(),
                            alt: alt.clone(),
                        });
                    }
                } else if in_link {
                    let shown = InlineStyle {
                        italic: true,
                        ..style
                    };
                    run.append(alt, format(shown, false));
                } else {
                    // `.ui-markdown__image-link`: a link to the source, named by its text.
                    let text = if alt.is_empty() {
                        src.clone()
                    } else {
                        alt.clone()
                    };
                    run.open_link(src.clone(), title.clone(), true);
                    let shown = InlineStyle {
                        italic: true,
                        link: true,
                        ..style
                    };
                    run.append(&text, format(shown, false));
                    run.open_links.pop();
                }
            }
        }
    }
    if pieces.is_empty() {
        pieces.push(Piece::Text(run.piece));
    } else {
        run.flush(&mut pieces);
    }
    if let Some(query) = &context.query {
        for piece in &mut pieces {
            if let Piece::Text(piece) = piece {
                mark_job(theme, &mut piece.job, query);
            }
        }
    }
    pieces
}
