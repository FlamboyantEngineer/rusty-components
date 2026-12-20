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

use crate::{
    MathDisplay, MathElement, MathPreview, MathRenderer, MathTypeset,
    math_preview::{KeptLayout, MathBox, MathColors},
    render_latex_math, sanitize_math_markup,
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

/// Inline math laid out in a text: the hidden character after its room, and its box.
pub(super) struct MathRoom {
    char: usize,
    laid: Arc<MathBox>,
    source: String,
    /// The text's baseline below the top of its line, and the line's height.
    text: (f32, f32),
}

/// The math typeset, kept under `id` while its source stays the same: none while the renderer
/// works or when it does not typeset.
pub(super) fn typeset(
    ui: &Ui,
    id: Id,
    math: &TokenMath,
    renderer: Option<MathRenderer<'_>>,
) -> Option<Arc<MathElement>> {
    let key = egui::util::hash(math);
    let kept: Option<(u64, Option<Arc<MathElement>>)> = ui.data(|data| data.get_temp(id));
    if let Some((kept_key, kept)) = kept
        && kept_key == key
    {
        return kept;
    }
    let display = if math.display {
        MathDisplay::Display
    } else {
        MathDisplay::Inline
    };
    let answer = match renderer {
        Some(renderer) => renderer(&math.source, display),
        None => render_latex_math(&math.source, display),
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
    ui.data_mut(|data| data.insert_temp(id, (key, typeset.clone())));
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
    math: (Arc<MathElement>, &TokenMath),
    (job, chars): (&mut LayoutJob, &mut usize),
    format: &TextFormat,
) -> MathRoom {
    let theme = Theme::of(ui);
    let size = math_size(format.font_id.size);
    let bold = theme.font(size, Weight::Strong).family;
    let colors = MathColors {
        text: format.color,
        danger: theme.tokens.danger.color(),
    };
    let laid = KeptLayout::of(ui, id, math.0, size, bold, colors);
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
    // A no-break space, so the room and its character stay on one row.
    job.append("\u{a0}", laid.width, hidden);
    let room = MathRoom {
        char: *chars,
        laid,
        source: math.1.source.clone(),
        text: (above, height),
    };
    *chars += 1;
    room
}

/// Paints inline math in its rooms of `galley`, drawn at `origin`, each on the baseline of its
/// row's text, and names each as math to assistive technology.
pub(super) fn paint_rooms(
    ui: &mut Ui,
    (galley, origin): (&Galley, Pos2),
    rooms: &[MathRoom],
    id: Id,
) {
    for (index, room) in rooms.iter().enumerate() {
        let (above, height) = room.text;
        let at = galley.pos_from_cursor(CCursor::new(room.char));
        let row_height = at.height();
        let baseline = at.min.y + (row_height - height) / 2.0 + above;
        let left = at.min.x - room.laid.width;
        let origin = origin.to_vec2();
        room.laid.paint(ui.painter(), pos2(left, baseline) + origin);
        let rect = egui::Rect::from_min_max(
            pos2(left, baseline - room.laid.ascent),
            pos2(at.min.x, baseline + room.laid.descent),
        )
        .translate(origin);
        let response = ui.interact(rect, id.with(("math", index)), Sense::hover());
        let source = room.source.clone();
        response.widget_info(|| WidgetInfo::labeled(Role::Math, true, &source));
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
