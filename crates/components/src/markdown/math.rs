//! Math among a Markdown text's tokens (RC-MARKDOWN-2.16, RC-COMMENT-THREAD-3.7): a token that
//! stands for math is typeset in the flow of its line, or on a line of its own for display math,
//! and shows its source as written while it does not typeset.

use std::sync::Arc;

use egui::{
    Align, Color32, FontId, Galley, Id, Pos2, Response, Sense, Stroke, Ui, WidgetInfo,
    accesskit::Role,
    epaint::text::cursor::CCursor,
    pos2,
    text::{LayoutJob, TextFormat},
};
use rusty_theme::{Theme, Weight};

use super::Run;
use crate::common::access::Describe as _;
use crate::{
    DEFAULT_MATH_MAX_LENGTH, MathDisplay, MathElement, MathPreview, MathRenderer, MathTypeset,
    MessageToken, TokenKind,
    chat_text_tokens::{TokenPiece, list_text_tokens, split_text_tokens},
    comment_math::{CommentMathPart, split_comment_math},
    common::memory::{recall, remember},
    math_preview::{MathBox, MathColors, is_math_too_long, lay_out, typeset_latex},
    sanitize_math_markup,
};

/// Math a token stands for: its LaTeX source and whether it is display math.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) struct TokenMath {
    pub(crate) source: String,
    pub(crate) display: bool,
}

/// The math among a text's tokens, by the tokens' order, and what typesets it.
#[derive(Clone, Copy, Default)]
pub(crate) struct MarkdownMath<'a> {
    pub(crate) tokens: &'a [Option<TokenMath>],
    pub(crate) renderer: Option<MathRenderer<'a>>,
}

impl MarkdownMath<'_> {
    /// The math token `index` stands for, if any.
    pub(super) fn of(&self, index: usize) -> Option<&TokenMath> {
        self.tokens.get(index).and_then(Option::as_ref)
    }
}

/// A text's tokens with its math as tokens too, and the math each stands for, by the tokens'
/// order: math is read only between the host's tokens, which keep their own text.
pub(crate) struct MathTokens {
    pub(crate) tokens: Vec<MessageToken>,
    pub(crate) math: Vec<Option<TokenMath>>,
}

/// Finds the math in `text` between its `tokens` (RC-CHAT-PARTS-2.5), with the comments' rules
/// (RC-COMMENT-THREAD-3.7).
pub(crate) fn math_tokens(text: &str, tokens: &[MessageToken]) -> MathTokens {
    let listed = list_text_tokens(text, tokens);
    let mut out = MathTokens {
        tokens: Vec::with_capacity(listed.len()),
        math: Vec::with_capacity(listed.len()),
    };
    let mut at = 0;
    for piece in split_text_tokens(text, &listed) {
        match piece {
            TokenPiece::Token(index) => {
                let Some(&token) = listed.get(index) else {
                    continue;
                };
                at = token.range.end;
                out.tokens.push(token.clone());
                out.math.push(None);
            }
            TokenPiece::Text(run) => {
                append_math(run, at, &mut out.tokens, &mut out.math);
                at += run.len();
            }
        }
    }
    out
}

/// Appends a token for each math span of `run`, which starts at byte `start` of the text the
/// tokens belong to, and the math it stands for (RC-COMMENT-THREAD-3.7).
pub(crate) fn append_math(
    run: &str,
    start: usize,
    tokens: &mut Vec<MessageToken>,
    math: &mut Vec<Option<TokenMath>>,
) {
    let mut from = start;
    for part in split_comment_math(run) {
        match part {
            CommentMathPart::Text(text) => from += text.len(),
            CommentMathPart::Math {
                source,
                display,
                raw,
            } => {
                let mut token = MessageToken::new(TokenKind::Reference, "math", raw);
                token.range = from..from + raw.len();
                from += raw.len();
                tokens.push(token);
                math.push(Some(TokenMath {
                    source: source.to_owned(),
                    display,
                }));
            }
        }
    }
}

/// Inline math laid out in a text: the hidden character after its room, and its box.
pub(super) struct MathRoom {
    char: usize,
    laid: Arc<MathBox>,
    source: String,
    /// The text's baseline below the top of its line, and the line's height.
    text: (f32, f32),
}

/// The math typeset, kept under `id` while its source stays the same and it is drawn: none while
/// the renderer works, when it does not typeset, or when the source is longer than a preview
/// typesets.
pub(super) fn typeset(
    ui: &Ui,
    id: Id,
    math: &TokenMath,
    renderer: Option<MathRenderer<'_>>,
) -> Option<Arc<MathElement>> {
    let key = egui::util::hash(math);
    if let Some(kept) = recall(ui.ctx(), id, key) {
        return kept;
    }
    let display = if math.display {
        MathDisplay::Display
    } else {
        MathDisplay::Inline
    };
    let answer = if is_math_too_long(&math.source, DEFAULT_MATH_MAX_LENGTH) {
        MathTypeset::Invalid(String::new())
    } else {
        renderer.map_or_else(
            || typeset_latex(ui.ctx(), &math.source, display),
            |renderer| renderer(&math.source, display),
        )
    };
    let typeset = match answer {
        MathTypeset::Ready(markup) => sanitize_math_markup(&markup).map(Arc::new),
        MathTypeset::Invalid(_) => None,
        MathTypeset::Pending => {
            // Asked again next frame; the source shows until then.
            ui.ctx().request_repaint();
            return None;
        }
    };
    remember(ui.ctx(), id, key, typeset.clone());
    typeset
}

/// The type size of comment math: `.ui-math-preview__math math { font-size: 1.1em }`.
fn math_size(size: f32) -> f32 {
    size * 1.1
}

/// Where a line of `format` puts its baseline below its top, and its height.
fn text_metrics(ui: &Ui, format: &TextFormat) -> (f32, f32) {
    let mut job = LayoutJob::default();
    job.append("x", 0.0, format.clone());
    let galley = ui.fonts_mut(|fonts| fonts.layout_job(job));
    let above = galley
        .rows
        .first()
        .and_then(|row| row.glyphs.first())
        .map_or(0.0, |glyph| glyph.pos.y);
    (above, galley.size().y)
}

/// Appends a room for inline `math` laid out at the text's `format`: a hidden character after
/// the math's width, whose line is tall enough for the math, the text centered in it.
pub(super) fn append_room(
    ui: &Ui,
    id: Id,
    math: (&Arc<MathElement>, &TokenMath),
    run: &mut Run,
    format: &TextFormat,
) {
    let theme = Theme::of(ui);
    let size = math_size(format.font_id.size);
    let bold = theme.font(size, Weight::Strong).family;
    let colors = MathColors {
        text: format.color,
        canvas: theme.canvas(),
        danger: theme.tokens.danger.color(),
    };
    let laid = lay_out(ui, id, math.0, size, &bold, colors);
    let (above, height) = text_metrics(ui, format);
    let grow = f32::max(laid.ascent - above, laid.descent - (height - above)).max(0.0);
    let mut hidden = format.clone();
    hidden.font_id = FontId::new(0.01, format.font_id.family.clone());
    hidden.color = Color32::TRANSPARENT;
    hidden.underline = Stroke::NONE;
    hidden.strikethrough = Stroke::NONE;
    hidden.background = Color32::TRANSPARENT;
    hidden.line_height = Some(height + 2.0 * grow);
    hidden.valign = Align::Center;
    if run.in_link() {
        // The room is before its character: a link that starts with it takes it in from here.
        run.piece.job.append("\u{a0}", 0.0, hidden.clone());
        run.chars += 1;
    }
    // A no-break space, so the room and its character stay on one row.
    run.piece.job.append("\u{a0}", laid.width, hidden);
    run.piece.rooms.push(MathRoom {
        char: run.chars,
        laid,
        source: math.1.source.clone(),
        text: (above, height),
    });
    run.chars += 1;
    run.extend_link(&math.1.source);
}

/// Paints inline math in its rooms of `galley`, drawn at `origin`, each on the baseline of its
/// row's text, and names each as math to assistive technology.
pub(super) fn paint_rooms(ui: &Ui, (galley, origin): (&Galley, Pos2), rooms: &[MathRoom], id: Id) {
    // Lengths written in the source never draw math outside its text (RC-MATH-PREVIEW-1.6).
    let text = galley.rect.translate(origin.to_vec2()).expand(2.0);
    let painter = ui.painter().with_clip_rect(ui.clip_rect().intersect(text));
    for (index, room) in rooms.iter().enumerate() {
        let (above, height) = room.text;
        let at = galley.pos_from_cursor(CCursor::new(room.char));
        let row_height = at.height();
        let baseline = at.min.y + (row_height - height) / 2.0 + above;
        let left = at.min.x - room.laid.width;
        let origin = origin.to_vec2();
        room.laid.paint(&painter, pos2(left, baseline) + origin);
        let rect = egui::Rect::from_min_max(
            pos2(left, baseline - room.laid.ascent),
            pos2(at.min.x, baseline + room.laid.descent),
        )
        .translate(origin);
        let response = ui.interact(rect, id.with(("math", index)), Sense::hover());
        let source = room.source.clone();
        response.describe(&|| WidgetInfo::labeled(Role::Math, true, &source));
    }
}

/// Display math on a line of its own, centered, `margin-block: 4px`; it scrolls sideways when
/// wider than its room.
pub(super) fn draw_display(
    ui: &mut Ui,
    id: Id,
    math: &TokenMath,
    renderer: Option<MathRenderer<'_>>,
) -> Response {
    ui.add_space(4.0);
    let mut preview = MathPreview::new(&math.source)
        .display(MathDisplay::Display)
        .id_salt(id);
    if let Some(renderer) = renderer {
        preview = preview.renderer(renderer);
    }
    let shown = preview.show(ui).response;
    ui.add_space(4.0);
    shown
}
