//! Code block: a block of code to read and reuse, under a header with its title, Copy and an
//! optional Apply (`specs/CODE-BLOCK.md`, after ui-components' `CodeBlock`).

mod view;

use std::{borrow::Cow, collections::BTreeMap, ops::Range, sync::Arc};

use egui::{
    Color32, CornerRadius, FontId, Galley, Id, IdSalt, Margin, Rect, Response, Sense, Stroke, Ui,
    Vec2, WidgetInfo,
    accesskit::Role,
    pos2,
    text::{LayoutJob, TextFormat},
    vec2,
};
use rusty_theme::{Size, Theme, Weight};

use crate::common::access::Describe as _;
use crate::common::part::{slice_part, str_part};
use crate::{
    Button, CodeToken, CopyButton, TextMatchQuery, Variant,
    code_syntax::{Reader, TokenColors, retokenize},
    common::{
        focus_visible,
        memory::{recall, remember},
        paint_focus_inset, setters,
    },
    sideways_scroll::scroll_sideways,
    strings,
    text_match::{mark_color, published_query},
    tokenize_code,
};

/// What a block holds.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CodeBlockVariant {
    /// Code, highlighted by its language.
    #[default]
    Code,
    /// Commands after a prompt, and their output.
    Terminal,
}

/// How a line stands out (`CodeBlockLine` `variant`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CodeLineMark {
    /// An added line, tinted with the success tone.
    Added,
    /// A removed line, tinted with the danger tone.
    Removed,
    /// A line that draws the eye, tinted with the accent and barred at its start.
    Highlighted,
}

/// What [`CodeBlock::show`] reports.
#[derive(Debug)]
pub struct CodeBlockResponse {
    /// The block.
    pub response: Response,
    /// Apply was pressed: the block's value (`onApply`).
    pub applied: Option<String>,
    /// Copy was pressed this frame.
    pub copied: bool,
    /// The text selected in a block that [scrolls in a box](CodeBlock::view_height), in bytes of the
    /// code; `None` while nothing is.
    pub selection: Option<Range<usize>>,
}

/// A block of code under a header, as ui-components' `CodeBlock` (RC-CODE-BLOCK-1).
///
/// With [`view_height`](Self::view_height) it reads a text of any length, such as a log of some
/// hundred thousand lines, in a box that scrolls:
///
/// ```no_run
/// # fn show(ui: &mut egui::Ui, log: &str) {
/// use rusty_components::CodeBlock;
///
/// CodeBlock::new(log)
///     .title("build.log")
///     .line_numbers(true)
///     .view_height(ui.available_height())
///     .bare(true)
///     .allows_search(true)
///     .show(ui);
/// # }
/// ```
#[must_use = "show it with `.show(ui)`"]
#[derive(Debug)]
pub struct CodeBlock<'a> {
    code: &'a str,
    id_salt: Option<IdSalt>,
    title: Option<String>,
    language: Option<String>,
    variant: CodeBlockVariant,
    prompt: String,
    line_numbers: bool,
    first_line_number: usize,
    wrap: bool,
    small: bool,
    tokens: Option<&'a [CodeToken]>,
    apply: Option<String>,
    marks: BTreeMap<usize, CodeLineMark>,
    footer: Option<String>,
    in_reply: bool,
    view_height: Option<f32>,
    bare: bool,
    searchable: bool,
}

/// The sizes of a block's code.
struct Metrics {
    pad_x: f32,
    pad_y: f32,
    font: FontId,
    line_height: f32,
    char_width: f32,
    /// Where the code starts: after the numbers, or the padding.
    gutter: f32,
}

/// One line as the block draws it.
#[derive(Clone, Debug)]
struct Line {
    /// The line's text, without its line break.
    range: Range<usize>,
    /// A terminal line: a command (`true`) or output.
    command: Option<bool>,
    /// A command line that shows the prompt (not a continuation).
    prompted: bool,
}

impl<'a> CodeBlock<'a> {
    /// A code block of `code`, exactly as given.
    pub fn new(code: &'a str) -> Self {
        Self {
            code,
            id_salt: None,
            title: None,
            language: None,
            variant: CodeBlockVariant::Code,
            prompt: "$".to_owned(),
            line_numbers: false,
            first_line_number: 1,
            wrap: false,
            small: false,
            tokens: None,
            apply: None,
            marks: BTreeMap::new(),
            footer: None,
            in_reply: false,
            view_height: None,
            bare: false,
            searchable: false,
        }
    }

    /// Draws the block as code in a chat reply: a rounded card on one surface, its language in
    /// the text's own type over the code (`.ui-chat-parts .ui-code-block`).
    #[cfg(feature = "conversation")]
    pub(crate) fn in_reply(mut self) -> Self {
        self.in_reply = true;
        self
    }

    setters! {
        /// Keys the block's state. Without it a block is keyed by its name and its place among
        /// the blocks of that name in its `Ui`, so blocks side by side never share an id.
        id_salt(id_salt: impl std::hash::Hash + std::fmt::Debug) = Some(IdSalt::new(id_salt));
        /// The header's title; the language, or "Code" or "Terminal", by default.
        title(title: impl Into<String>) = Some(title.into());
        /// The code's language, which also picks its highlighting (`json`, `ts`, `py`, `sh`…).
        language(language: impl Into<String>) = Some(language.into());
        /// Code (the default) or a terminal of commands and output.
        variant(variant: CodeBlockVariant) = variant;
        /// A terminal block's prompt; `$` by default.
        prompt(prompt: impl Into<String>) = prompt.into();
        /// Numbers the lines, from `first` (1 by default, `firstLineNumber`).
        line_numbers(on: bool) = on;
        /// The first line's number.
        first_line_number(first: usize) = first;
        /// Wraps long lines (`wrap="soft"`) instead of scrolling sideways.
        wrap(wrap: bool) = wrap;
        /// The small size: tighter padding and one step smaller type (`size="sm"`).
        small(small: bool) = small;
        /// The caller's tokens of the code, covering it exactly in order, in place of the language's
        /// highlighting (`tokenize`).
        tokens(tokens: &'a [CodeToken]) = Some(tokens);
        /// Shows Apply, named `label` (or "Apply"), which reports the block's value in `applied`.
        apply(label: Option<&str>) = Some(label.unwrap_or(strings::CODE_BLOCK_APPLY).to_owned());
        /// Shows the code in a box `height` tall that scrolls both ways, for a text of any length: only
        /// the lines in view are laid out, and the reader selects and copies text in it. Its lines do
        /// not wrap, whatever [`wrap`](Self::wrap) says (RC-CODE-BLOCK-4). A height that is no number of
        /// at least zero leaves the block as tall as its code.
        view_height(height: f32) = crate::layout::bound(height).filter(|height| height.is_finite());
        /// Leaves out the panel and the header, for a view that has a title and a frame of its own; the
        /// title still names the block (RC-CODE-BLOCK-4.6).
        bare(bare: bool) = bare;
        /// Opens a find bar with Ctrl+F (Cmd+F on a Mac) in a block with a
        /// [`view_height`](Self::view_height) (RC-CODE-BLOCK-4.5); off by default.
        allows_search(on: bool) => searchable = on;
    }

    /// Marks line `index` (from 0): added, removed or highlighted.
    pub fn mark_line(mut self, index: usize, mark: CodeLineMark) -> Self {
        self.marks.insert(index, mark);
        self
    }

    /// Text under the code, under a rule, such as a caption.
    pub fn footer(mut self, footer: impl Into<String>) -> Self {
        self.footer = Some(footer.into());
        self
    }

    /// The lines of the code: their ranges, and for a terminal block whether each is a command
    /// (RC-CODE-BLOCK-3.1).
    fn lines(&self) -> Vec<Line> {
        self.lines_after(Vec::new())
    }

    /// [`Self::lines`] given the first ones, the last of which is read again: the code may have
    /// grown on it.
    fn lines_after(&self, mut lines: Vec<Line>) -> Vec<Line> {
        let code = self.code;
        let mut start = lines.pop().map_or(0, |line| line.range.start);
        loop {
            let end = str_part(code, start..)
                .find('\n')
                .map_or(code.len(), |at| start + at);
            let text_end = if end > start && code.as_bytes().get(end - 1) == Some(&b'\r') {
                end - 1
            } else {
                end
            };
            lines.push(Line {
                range: start..text_end,
                command: None,
                prompted: false,
            });
            if end == code.len() {
                break;
            }
            start = end + 1;
        }
        // The empty line after a final line break is no line of its own.
        if lines.len() > 1 && lines.last().is_some_and(|line| line.range.is_empty()) {
            lines.pop();
        }
        if self.variant == CodeBlockVariant::Terminal {
            let mut continues = false;
            for line in &mut lines {
                let text = str_part(code, line.range.clone());
                let prompted = text == self.prompt
                    || text
                        .strip_prefix(self.prompt.as_str())
                        .is_some_and(|rest| rest.starts_with(' '));
                let command = prompted || continues;
                line.command = Some(command);
                line.prompted = prompted;
                let slashes = text.len() - text.trim_end_matches('\\').len();
                continues = command && slashes % 2 == 1;
            }
        }
        lines
    }

    /// The block's value: the code, or a terminal block's commands without their prompts
    /// (RC-CODE-BLOCK-2.1).
    fn value(&self, lines: &[Line]) -> (Cow<'a, str>, usize) {
        if self.variant == CodeBlockVariant::Code {
            return (Cow::Borrowed(self.code), 0);
        }
        let separator = if self.code.contains("\r\n") {
            "\r\n"
        } else {
            "\n"
        };
        let mut parts = Vec::new();
        let mut count = 0;
        for line in lines.iter().filter(|line| line.command == Some(true)) {
            let text = str_part(self.code, line.range.clone());
            if line.prompted {
                count += 1;
                let command = text
                    .strip_prefix(self.prompt.as_str())
                    .unwrap_or(text)
                    .strip_prefix(' ')
                    .unwrap_or("");
                parts.push(command);
            } else {
                parts.push(text);
            }
        }
        if count == 0 {
            return (Cow::Borrowed(self.code), 0);
        }
        (Cow::Owned(parts.join(separator)), count)
    }

    /// The title, or what stands for it (RC-CODE-BLOCK-1.1).
    fn shown_title(&self) -> String {
        self.title
            .clone()
            .or_else(|| self.language.clone())
            .unwrap_or_else(|| {
                match self.variant {
                    CodeBlockVariant::Code => strings::CODE_BLOCK_CODE,
                    CodeBlockVariant::Terminal => strings::CODE_BLOCK_TERMINAL,
                }
                .to_owned()
            })
    }

    /// Draws the block.
    pub fn show(self, ui: &mut Ui) -> CodeBlockResponse {
        let theme = Theme::of(ui);
        let tokens_theme = theme.tokens;
        let salt = self.id_salt.unwrap_or_else(|| {
            crate::common::memory::own_salt(
                ui,
                (
                    "rusty-code-block",
                    self.title.as_deref(),
                    self.language.as_deref(),
                ),
            )
        });
        let id = ui.make_persistent_id(salt);
        let index = self
            .view_height
            .map(|height| (view::index(ui, id, &self), height));
        let read;
        let lines = if let Some((index, _)) = &index {
            index.lines()
        } else {
            read = self.lines();
            &read
        };
        let (value, commands) = self.value(lines);
        let title = self.shown_title();
        let copy_label = match (self.variant, commands) {
            (CodeBlockVariant::Code, _) => strings::CODE_BLOCK_COPY.to_owned(),
            (CodeBlockVariant::Terminal, 0) => strings::CODE_BLOCK_COPY_OUTPUT.to_owned(),
            (CodeBlockVariant::Terminal, count) => strings::code_block_copy_commands(count),
        };
        let highlighted_tokens;
        let tokens = match (self.tokens, self.variant) {
            (_, CodeBlockVariant::Terminal) => None,
            (Some(tokens), _) => Some(tokens),
            (None, _) => {
                highlighted_tokens = self
                    .language
                    .as_deref()
                    .and_then(|language| highlighted(ui.ctx(), id, language, self.code));
                highlighted_tokens.as_deref()
            }
        };
        let query = published_query(ui.ctx());
        let mut applied = None;
        let mut copied = false;
        let mut selection = None;
        // In a reply: `border-color: transparent; border-radius: var(--ref-radius-xl)`.
        let (border, radius) = if self.in_reply {
            (egui::Color32::TRANSPARENT, tokens_theme.radius_xl)
        } else {
            (theme.border(), tokens_theme.radius)
        };
        let frame = if self.bare {
            egui::Frame::new()
        } else {
            egui::Frame::new()
                .fill(theme.surface())
                .stroke(Stroke::new(1.0, border))
                .corner_radius(rusty_theme::radius(radius))
        };
        let members = crate::common::access::Members::of(ui);
        let inner = frame.show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
            if !self.bare {
                let label = (title.as_str(), copy_label.as_str());
                (applied, copied) = self.header(ui, &theme, id, label, value.as_ref());
            }
            if let Some((index, height)) = &index {
                let view = view::View::new(&self, ui, id, index, tokens, query.as_ref());
                selection = view.show(ui, *height);
            } else {
                self.code_area(ui, &theme, id, lines, tokens, query.as_ref());
            }
            if let Some(footer) = &self.footer {
                let top = ui.cursor().top();
                ui.painter().hline(
                    ui.max_rect().x_range(),
                    top,
                    Stroke::new(1.0, theme.border()),
                );
                // `.ui-code-block__footer { padding: 6px 12px }`, muted small type.
                let (x, y) = if self.small { (10, 4) } else { (12, 6) };
                egui::Frame::new()
                    .inner_margin(Margin::symmetric(x, y))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        let size = if self.small {
                            tokens_theme.font_size_xs
                        } else {
                            tokens_theme.font_size_sm
                        };
                        ui.label(
                            crate::common::rich(&theme, footer, theme.font(size, Weight::Regular))
                                .color(theme.muted()),
                        );
                    });
            }
        });
        let response = inner.response;
        // RC-CODE-BLOCK-1.1: a group named by its title.
        let group = ui.interact(response.rect, id.with("group"), Sense::hover());
        group.describe(&|| WidgetInfo::labeled(Role::Group, true, &title));
        members.join(&group);
        CodeBlockResponse {
            response,
            applied,
            copied,
            selection,
        }
    }

    /// The title, Apply and Copy over the code. Answers the value when Apply was pressed, and whether
    /// Copy was.
    fn header(
        &self,
        ui: &mut Ui,
        theme: &Theme,
        id: Id,
        (title, copy_label): (&str, &str),
        value: &str,
    ) -> (Option<String>, bool) {
        let tokens_theme = theme.tokens;
        let mut applied = None;
        let mut copied = false;
        // `.ui-code-block__header`: `padding: 2px 4px 2px 12px`, a rule under it; in a reply
        // `padding-block-start: 4px` and no rule.
        let header = egui::Frame::new()
            .inner_margin(Margin {
                left: if self.small { 10 } else { 12 },
                right: 4,
                top: if self.in_reply { 4 } else { 2 },
                bottom: 2,
            })
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.set_min_height(Size::Sm.control_height(tokens_theme));
                // The line is as tall as its buttons, not as egui's least control.
                ui.spacing_mut().interact_size.y = 0.0;
                crate::common::row_with_trail(
                    ui,
                    id.with("header"),
                    egui::Align::Center,
                    0.0,
                    8.0,
                    |ui| {
                        let size = if self.small {
                            tokens_theme.font_size_xs
                        } else {
                            tokens_theme.font_size_sm
                        };
                        // In a reply the title takes the text's color, font and strong weight.
                        let (font, color) = if self.in_reply {
                            (theme.font(size, Weight::Strong), theme.text())
                        } else {
                            (theme.mono(size), theme.muted())
                        };
                        ui.add(
                            egui::Label::new(crate::common::rich(theme, title, font).color(color))
                                .truncate()
                                .selectable(false),
                        );
                    },
                    |ui| {
                        ui.spacing_mut().item_spacing.x = 2.0;
                        if let Some(label) = &self.apply
                            && ui
                                .add(
                                    Button::new(label.as_str())
                                        .variant(Variant::Ghost)
                                        .size(Size::Sm),
                                )
                                .clicked()
                        {
                            applied = Some(value.to_owned());
                        }
                        copied = CopyButton::new(value)
                            .label(copy_label)
                            .variant(Variant::Ghost)
                            .size(Size::Sm)
                            .show(ui)
                            .copied;
                    },
                );
            });
        if !self.in_reply {
            let rule = header.response.rect;
            ui.painter().hline(
                rule.x_range(),
                rule.bottom(),
                Stroke::new(1.0, theme.border()),
            );
        }
        (applied, copied)
    }

    /// The sizes of a block of `count` lines.
    fn metrics(&self, ui: &Ui, theme: &Theme, count: usize) -> Metrics {
        // `padding: 10px 12px; font-size: 0.9em; line-height: 1.45`; small `8px 10px`, `0.8em`.
        let (pad_x, pad_y, scale) = if self.small {
            (10.0, 8.0, 0.8)
        } else {
            (12.0, 10.0, 0.9)
        };
        let font = theme.mono(theme.tokens.font_size_md * scale);
        let char_width = ui.fonts_mut(|fonts| fonts.glyph_width(&font, '0'));
        let last_number = self
            .first_line_number
            .saturating_add(count.saturating_sub(1));
        let digits = last_number.to_string().len();
        // `--ref-code-block-gutter: digits * 1ch + 20px`, numbers `padding-inline: 8px 12px`.
        let gutter = if self.line_numbers {
            digits as f32 * char_width + 20.0
        } else {
            pad_x
        };
        Metrics {
            pad_x,
            pad_y,
            line_height: font.size * 1.45,
            font,
            char_width,
            gutter,
        }
    }

    /// The tint of line `index` across `row`, when it is marked (RC-CODE-BLOCK-1.8).
    fn paint_mark(&self, painter: &egui::Painter, theme: &Theme, index: usize, row: Rect) {
        let Some(mark) = self.marks.get(&index) else {
            return;
        };
        let tokens = theme.tokens;
        let tint = |tone: Color32, amount: f32| Theme::mix(Color32::TRANSPARENT, tone, amount);
        let fill = match mark {
            CodeLineMark::Added => tint(tokens.success.color(), tokens.tint),
            CodeLineMark::Removed => tint(tokens.danger.color(), tokens.tint),
            CodeLineMark::Highlighted => tint(theme.accent(), tokens.tint_subtle),
        };
        painter.rect_filled(row, CornerRadius::ZERO, fill);
        if *mark == CodeLineMark::Highlighted {
            painter.rect_filled(
                Rect::from_min_size(row.min, vec2(2.0, row.height())),
                CornerRadius::ZERO,
                theme.accent(),
            );
        }
    }

    /// The number of line `index`, right-aligned in the gutter that ends at `end`.
    fn paint_number(
        &self,
        painter: &egui::Painter,
        theme: &Theme,
        font: &FontId,
        index: usize,
        (end, top): (f32, f32),
    ) {
        if !self.line_numbers {
            return;
        }
        let number = self.first_line_number.saturating_add(index).to_string();
        let number = painter.layout_no_wrap(number, font.clone(), theme.muted());
        painter.galley(
            pos2(end - 12.0 - number.size().x, top),
            number,
            theme.muted(),
        );
    }

    /// `.ui-code-block__code`: the lines, a gutter of numbers when asked, scrolling sideways
    /// unless they wrap (RC-CODE-BLOCK-1.2, 1.3, 1.5, 1.6).
    fn code_area(
        &self,
        ui: &mut Ui,
        theme: &Theme,
        id: Id,
        lines: &[Line],
        tokens: Option<&[CodeToken]>,
        query: Option<&TextMatchQuery>,
    ) {
        let Metrics {
            pad_x,
            pad_y,
            font,
            line_height,
            char_width,
            gutter,
        } = self.metrics(ui, theme, lines.len());
        let width = ui.available_width();
        let wrap_width = if self.wrap {
            (width - gutter - pad_x).max(char_width * 8.0)
        } else {
            f32::INFINITY
        };
        let ctx = ui.ctx().clone();
        let lay_out = |line: &Line, tokens: Option<&[CodeToken]>| -> Arc<Galley> {
            let job = self.line_job(theme, &font, line_height, line, tokens, query, wrap_width);
            ctx.fonts_mut(|fonts| fonts.layout_job(job))
        };
        // The colours and marks of a line do not change its size.
        let look = (
            (&font, wrap_width.to_bits(), ui.pixels_per_point().to_bits()),
            (self.variant == CodeBlockVariant::Terminal, &self.prompt),
        );
        let measured = line_sizes(ui, id, self.code, lines, &look, &|line| {
            let size = lay_out(line, None).size();
            vec2(size.x, size.y.max(line_height))
        });
        // In a reply `.ui-code-block__code { padding-block-start: 2px }`.
        let pad_top = if self.in_reply { 2.0 } else { pad_y };
        let total_height: f32 =
            measured.sizes.iter().map(|size| size.y).sum::<f32>() + pad_top + pad_y;
        let content_width = measured
            .sizes
            .iter()
            .map(|size| size.x)
            .fold(0.0_f32, f32::max)
            + pad_x;
        let (area, _) = ui.allocate_exact_size(vec2(width, total_height), Sense::hover());
        let view = Rect::from_min_max(pos2(area.left() + gutter, area.top()), area.max);
        let scroll_id = id.with("scroll");
        let overflowing = !self.wrap && content_width > view.width() + 0.5;
        let mut offset = 0.0;
        let max_offset = (content_width - view.width()).max(0.0);
        // RC-CODE-BLOCK-1.3: scrolling code joins the tab order and scrolls with the arrows, the
        // pointer's wheel or a drag.
        let sense = if overflowing {
            Sense::FOCUSABLE | Sense::DRAG
        } else {
            Sense::hover()
        };
        let scroller = ui.interact(view, scroll_id, sense);
        if overflowing {
            offset = scroll_sideways(ui, &scroller, scroll_id, max_offset);
        }
        scroller.describe(&|| WidgetInfo::labeled(Role::Label, true, self.code));
        let painter = ui.painter_at(area);
        let mut y = area.top() + pad_top;
        let code_painter = painter.with_clip_rect(view.intersect(area));
        let clip = ui.clip_rect().y_range();
        for (index, (line, size)) in lines.iter().zip(&measured.sizes).enumerate() {
            let row = Rect::from_min_size(pos2(area.left(), y), vec2(area.width(), size.y));
            y += size.y;
            if !row.y_range().intersects(clip) {
                continue;
            }
            let y = row.top();
            self.paint_mark(&painter, theme, index, row);
            let galley = lay_out(line, tokens);
            code_painter.galley(pos2(view.left() - offset, y), galley, theme.text());
            self.paint_number(&painter, theme, &font, index, (area.left() + gutter, y));
        }
        if overflowing && focus_visible(&scroller) {
            paint_focus_inset(&painter, area, CornerRadius::ZERO, theme);
        }
    }

    /// One line's text as a layout: a terminal prompt muted, output muted, and code coloured by
    /// its tokens' types, the published query's hits marked.
    #[expect(
        clippy::too_many_arguments,
        reason = "a drawing step of one pass, split out for length: its arguments are that pass's state, not an API"
    )]
    fn line_job(
        &self,
        theme: &Theme,
        font: &FontId,
        line_height: f32,
        line: &Line,
        tokens: Option<&[CodeToken]>,
        query: Option<&TextMatchQuery>,
        wrap_width: f32,
    ) -> LayoutJob {
        let text = str_part(self.code, line.range.clone());
        let colors = TokenColors::in_block(theme);
        let plain = colors.format(None, font, line_height);
        let muted = TextFormat {
            color: theme.muted(),
            ..plain.clone()
        };
        let mut job = LayoutJob::default();
        job.wrap.max_width = wrap_width;
        // Pieces of the line, each with its format, before the query's marks split them.
        let pieces = match (line.command, tokens) {
            (Some(true), _) if line.prompted => {
                job.append(&format!("{} ", self.prompt), 0.0, muted);
                let start = (self.prompt.len() + 1).min(text.len());
                vec![(start..text.len(), plain)]
            }
            (Some(false), _) => vec![(0..text.len(), muted)],
            (None, Some(tokens)) => {
                // Tokens are in order: from the first that reaches the line to the first past it.
                let first = tokens.partition_point(|token| token.range.end <= line.range.start);
                let runs = slice_part(tokens, first..)
                    .iter()
                    .take_while(|token| token.range.start < line.range.end)
                    .map(|token| {
                        let format = colors.format(token.kind.as_deref(), font, line_height);
                        (token.range.clone(), format)
                    });
                crate::text_runs::pieces(text, line.range.start, runs, &plain)
            }
            (Some(true), _) | (None, None) => vec![(0..text.len(), plain)],
        };
        let hits = query.map(|query| query.ranges(text)).unwrap_or_default();
        for (range, format) in pieces {
            let part = str_part(text, range.clone());
            let marks = hits.iter().map(|hit| {
                let background = mark_color(theme, hit.term);
                let format = format.clone();
                (
                    hit.range.clone(),
                    TextFormat {
                        background,
                        ..format
                    },
                )
            });
            for (cut, format) in crate::text_runs::pieces(part, range.start, marks, &format) {
                job.append(str_part(part, cut), 0.0, format);
            }
        }
        job
    }
}

/// The sizes of a block's lines, kept while the block is drawn.
struct LineSizes {
    code: String,
    sizes: Vec<Vec2>,
    /// Held so that no other layout takes its address, which tells the font atlas it was made for.
    probe: Arc<Galley>,
}

/// The size `measure` answers for each of `lines`, worked out once while the block keeps showing
/// the same `code` in the same `look`: only the lines on screen are laid out in every frame. Code
/// that grew at its end, as streamed code does, is measured from its last line on.
fn line_sizes(
    ui: &Ui,
    id: Id,
    code: &str,
    lines: &[Line],
    look: &impl std::hash::Hash,
    measure: &dyn Fn(&Line) -> Vec2,
) -> Arc<LineSizes> {
    let id = id.with("sizes");
    let look = egui::util::hash(look);
    let probe = crate::common::atlas_probe(ui);
    let kept = recall::<Arc<LineSizes>>(ui.ctx(), id, look)
        .filter(|kept| Arc::ptr_eq(&kept.probe, &probe));
    let mut sizes = match kept {
        Some(kept) if kept.code == code => return kept,
        Some(kept) if code.starts_with(&kept.code) => {
            let whole = kept.sizes.len().saturating_sub(1);
            slice_part(&kept.sizes, ..whole).to_vec()
        }
        _ => Vec::new(),
    };
    sizes.extend(lines.iter().skip(sizes.len()).map(measure));
    let measured = Arc::new(LineSizes {
        code: code.to_owned(),
        sizes,
        probe,
    });
    remember(ui.ctx(), id, look, measured.clone());
    measured
}

/// A block's highlighted code, kept while the block is drawn.
struct Highlighted {
    language: String,
    code: String,
    tokens: Option<Arc<[CodeToken]>>,
}

/// Highlights `code` in `language` once while the block keeps showing the same text; code that
/// grew at its end, as streamed code does, is read again from the line above its end only
/// (RC-CODE-BLOCK-1.4).
fn highlighted(
    ctx: &egui::Context,
    id: Id,
    language: &str,
    code: &str,
) -> Option<Arc<[CodeToken]>> {
    let id = id.with("tokens");
    let kept = recall::<Arc<Highlighted>>(ctx, id, 0).filter(|kept| kept.language == language);
    let tokens = match kept {
        Some(kept) if kept.code == code => return kept.tokens.clone(),
        Some(kept) if code.starts_with(&kept.code) => {
            let grown = kept.code.len();
            Reader::for_language(language)
                .zip(kept.tokens.as_deref())
                .map(|(reader, old)| retokenize(reader, old, grown, code, grown..code.len()))
        }
        _ => tokenize_code(language, code),
    };
    let tokens = tokens.map(Arc::from);
    let highlighted = Highlighted {
        language: language.to_owned(),
        code: code.to_owned(),
        tokens: tokens.clone(),
    };
    remember(ctx, id, 0, Arc::new(highlighted));
    tokens
}
