//! Code block: a block of code to read and reuse, under a header with its title, Copy and an
//! optional Apply (`specs/CODE-BLOCK.md`, after ui-components' `CodeBlock`).

use std::{borrow::Cow, collections::BTreeMap, ops::Range, sync::Arc};

use egui::{
    Color32, CornerRadius, FontId, Galley, Id, IdSalt, Margin, Rect, Response, RichText, Sense,
    Stroke, Ui, Vec2, WidgetInfo,
    accesskit::Role,
    pos2,
    text::{LayoutJob, TextFormat},
    vec2,
};
use rusty_theme::{Size, Theme, Weight};

use crate::{
    Button, CodeToken, CopyButton, TextMatchQuery, Variant,
    code_syntax::{Reader, retokenize},
    common::{
        focus_visible,
        memory::{recall, remember},
        paint_focus_inset,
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
}

/// A block of code under a header, as ui-components' `CodeBlock` (RC-CODE-BLOCK-1).
#[must_use = "show it with `.show(ui)`"]
#[derive(Debug)]
pub struct CodeBlock<'a> {
    code: &'a str,
    id_salt: IdSalt,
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
}

/// One line as the block draws it.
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
            id_salt: IdSalt::new("rusty-code-block"),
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
        }
    }

    /// Draws the block as code in a chat reply: a rounded card on one surface, its language in
    /// the text's own type over the code (`.ui-chat-parts .ui-code-block`).
    #[cfg(feature = "conversation")]
    pub(crate) fn in_reply(mut self) -> Self {
        self.in_reply = true;
        self
    }

    /// Tells blocks with the same code apart.
    pub fn id_salt(mut self, id_salt: impl std::hash::Hash + std::fmt::Debug) -> Self {
        self.id_salt = IdSalt::new(id_salt);
        self
    }

    /// The header's title; the language, or "Code" or "Terminal", by default.
    pub fn title(mut self, title: impl Into<String>) -> Self {
        self.title = Some(title.into());
        self
    }

    /// The code's language, which also picks its highlighting (`json`, `ts`, `py`, `sh`…).
    pub fn language(mut self, language: impl Into<String>) -> Self {
        self.language = Some(language.into());
        self
    }

    /// Code (the default) or a terminal of commands and output.
    pub fn variant(mut self, variant: CodeBlockVariant) -> Self {
        self.variant = variant;
        self
    }

    /// A terminal block's prompt; `$` by default.
    pub fn prompt(mut self, prompt: impl Into<String>) -> Self {
        self.prompt = prompt.into();
        self
    }

    /// Numbers the lines, from `first` (1 by default, `firstLineNumber`).
    pub fn line_numbers(mut self, on: bool) -> Self {
        self.line_numbers = on;
        self
    }

    /// The first line's number.
    pub fn first_line_number(mut self, first: usize) -> Self {
        self.first_line_number = first;
        self
    }

    /// Wraps long lines (`wrap="soft"`) instead of scrolling sideways.
    pub fn wrap(mut self, wrap: bool) -> Self {
        self.wrap = wrap;
        self
    }

    /// The small size: tighter padding and one step smaller type (`size="sm"`).
    pub fn small(mut self, small: bool) -> Self {
        self.small = small;
        self
    }

    /// The caller's tokens of the code, covering it exactly in order, in place of the language's
    /// highlighting (`tokenize`).
    pub fn tokens(mut self, tokens: &'a [CodeToken]) -> Self {
        self.tokens = Some(tokens);
        self
    }

    /// Shows Apply, named `label` (or "Apply"), which reports the block's value in `applied`.
    pub fn apply(mut self, label: Option<&str>) -> Self {
        self.apply = Some(label.unwrap_or(strings::CODE_BLOCK_APPLY).to_owned());
        self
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
        let code = self.code;
        let mut lines = Vec::new();
        let mut start = 0;
        loop {
            let end = code
                .get(start..)
                .unwrap_or_default()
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
                let text = code.get(line.range.clone()).unwrap_or_default();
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
            let text = self.code.get(line.range.clone()).unwrap_or_default();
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

    /// Draws the block.
    pub fn show(self, ui: &mut Ui) -> CodeBlockResponse {
        let theme = Theme::of(ui);
        let tokens_theme = theme.tokens;
        let id = ui.make_persistent_id(self.id_salt);
        let lines = self.lines();
        let (value, commands) = self.value(&lines);
        let title = self
            .title
            .clone()
            .or_else(|| self.language.clone())
            .unwrap_or_else(|| {
                match self.variant {
                    CodeBlockVariant::Code => strings::CODE_BLOCK_CODE,
                    CodeBlockVariant::Terminal => strings::CODE_BLOCK_TERMINAL,
                }
                .to_owned()
            });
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
        // In a reply: `border-color: transparent; border-radius: var(--ref-radius-xl)`.
        let (border, radius) = if self.in_reply {
            (egui::Color32::TRANSPARENT, tokens_theme.radius_xl)
        } else {
            (theme.border(), tokens_theme.radius)
        };
        let frame = egui::Frame::new()
            .fill(theme.surface())
            .stroke(Stroke::new(1.0, border))
            .corner_radius(rusty_theme::radius(radius));
        let inner = frame.show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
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
                                egui::Label::new(RichText::new(&title).font(font).color(color))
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
                                applied = Some(value.to_string());
                            }
                            copied = CopyButton::new(value.as_ref())
                                .label(copy_label.clone())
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
            self.code_area(ui, &theme, id, &lines, tokens, query.as_ref());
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
                            RichText::new(footer)
                                .font(theme.font(size, Weight::Regular))
                                .color(theme.muted()),
                        );
                    });
            }
        });
        let response = inner.response;
        // RC-CODE-BLOCK-1.1: a group named by its title.
        let group = ui.interact(response.rect, id.with("group"), Sense::hover());
        group.widget_info(|| WidgetInfo::labeled(Role::Group, true, &title));
        CodeBlockResponse {
            response,
            applied,
            copied,
        }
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
        let tokens_theme = theme.tokens;
        // `padding: 10px 12px; font-size: 0.9em; line-height: 1.45`; small `8px 10px`, `0.8em`.
        let (pad_x, pad_y, scale) = if self.small {
            (10.0, 8.0, 0.8)
        } else {
            (12.0, 10.0, 0.9)
        };
        let font = theme.mono(tokens_theme.font_size_md * scale);
        let line_height = font.size * 1.45;
        let char_width = ui.fonts_mut(|fonts| fonts.glyph_width(&font, '0'));
        let last_number = self.first_line_number + lines.len().saturating_sub(1);
        let digits = last_number.to_string().len();
        // `--ref-code-block-gutter: digits * 1ch + 20px`, numbers `padding-inline: 8px 12px`.
        let gutter = if self.line_numbers {
            digits as f32 * char_width + 20.0
        } else {
            pad_x
        };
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
        scroller.widget_info(|| WidgetInfo::labeled(Role::Label, true, self.code));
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
            if let Some(mark) = self.marks.get(&index) {
                let tint =
                    |tone: Color32, amount: f32| Theme::mix(Color32::TRANSPARENT, tone, amount);
                let fill = match mark {
                    CodeLineMark::Added => tint(tokens_theme.success.color(), tokens_theme.tint),
                    CodeLineMark::Removed => tint(tokens_theme.danger.color(), tokens_theme.tint),
                    CodeLineMark::Highlighted => tint(theme.accent(), tokens_theme.tint_subtle),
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
            let galley = lay_out(line, tokens);
            code_painter.galley(pos2(view.left() - offset, y), galley, theme.text());
            if self.line_numbers {
                let number = (self.first_line_number + index).to_string();
                let number = painter.layout_no_wrap(number, font.clone(), theme.muted());
                painter.galley(
                    pos2(area.left() + gutter - 12.0 - number.size().x, y),
                    number,
                    theme.muted(),
                );
            }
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
        let tokens_theme = theme.tokens;
        let text = self.code.get(line.range.clone()).unwrap_or_default();
        let plain = TextFormat {
            font_id: font.clone(),
            color: theme.text(),
            line_height: Some(line_height),
            ..TextFormat::default()
        };
        let mut job = LayoutJob::default();
        job.wrap.max_width = wrap_width;
        job.wrap.break_anywhere = true;
        // Pieces of the line, each with its format, before the query's marks split them.
        let mut pieces: Vec<(Range<usize>, TextFormat)> = Vec::new();
        match line.command {
            Some(true) => {
                if line.prompted {
                    let muted = TextFormat {
                        color: theme.muted(),
                        ..plain.clone()
                    };
                    job.append(&format!("{} ", self.prompt), 0.0, muted);
                    let start = line.range.start + self.prompt.len();
                    let start =
                        (start + usize::from(text.len() > self.prompt.len())).min(line.range.end);
                    pieces.push((start..line.range.end, plain.clone()));
                } else {
                    pieces.push((line.range.clone(), plain.clone()));
                }
            }
            Some(false) => pieces.push((
                line.range.clone(),
                TextFormat {
                    color: theme.muted(),
                    ..plain.clone()
                },
            )),
            None => match tokens {
                Some(tokens) => {
                    // Tokens are in order and do not overlap: start at the first that reaches
                    // the line and stop at the first past it.
                    let first = tokens.partition_point(|token| token.range.end <= line.range.start);
                    // Tokens of the code of a moment ago may cut a character or leave text out:
                    // the character goes with the later token, the text left out shows plain.
                    let mut at = line.range.start;
                    for token in tokens
                        .get(first..)
                        .unwrap_or_default()
                        .iter()
                        .take_while(|token| token.range.start < line.range.end)
                    {
                        let start = self.code.floor_char_boundary(token.range.start).max(at);
                        let end = self.code.floor_char_boundary(token.range.end);
                        let end = end.min(line.range.end);
                        if start >= end {
                            continue;
                        }
                        if start > at {
                            pieces.push((at..start, plain.clone()));
                        }
                        at = end;
                        let color = match token.kind.as_deref() {
                            Some("keyword") => theme.accent_ink(),
                            Some("string" | "key") => tokens_theme.success.color(),
                            Some("number" | "literal") => tokens_theme.warning.color(),
                            Some("comment" | "punctuation") => theme.muted(),
                            _ => theme.text(),
                        };
                        pieces.push((
                            start..end,
                            TextFormat {
                                color,
                                italics: token.kind.as_deref() == Some("comment"),
                                ..plain.clone()
                            },
                        ));
                    }
                    if at < line.range.end {
                        pieces.push((at..line.range.end, plain.clone()));
                    }
                }
                None => pieces.push((line.range.clone(), plain.clone())),
            },
        }
        let hits: Vec<(Range<usize>, usize)> = query
            .map(|query| {
                query
                    .ranges(text)
                    .into_iter()
                    .map(|hit| {
                        (
                            hit.range.start + line.range.start..hit.range.end + line.range.start,
                            hit.term,
                        )
                    })
                    .collect()
            })
            .unwrap_or_default();
        for (range, format) in pieces {
            let mut at = range.start;
            for (hit, term) in &hits {
                let start = hit.start.max(at);
                let end = hit.end.min(range.end);
                if start >= end {
                    continue;
                }
                job.append(
                    self.code.get(at..start).unwrap_or_default(),
                    0.0,
                    format.clone(),
                );
                job.append(
                    self.code.get(start..end).unwrap_or_default(),
                    0.0,
                    TextFormat {
                        background: mark_color(theme, *term),
                        ..format.clone()
                    },
                );
                at = end;
            }
            job.append(
                self.code.get(at..range.end).unwrap_or_default(),
                0.0,
                format,
            );
        }
        if job.sections.is_empty() {
            job.append("", 0.0, plain);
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
            kept.sizes.get(..whole).unwrap_or_default().to_vec()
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
