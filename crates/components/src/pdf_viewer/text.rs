//! A page's text layer: the Unicode of every glyph hayro draws, where it is drawn, read into lines
//! the find searches and the reader selects (RC-PDF-VIEWER-2.2).

use std::ops::Range;

use egui::{Pos2, Rect, pos2};
use hayro::hayro_interpret::font::{Glyph, GlyphRun};
use hayro::hayro_interpret::hayro_cmap::BfString;
use hayro::hayro_interpret::util::TransformExt as _;
use hayro::hayro_interpret::{
    BlendMode, ClipPath, Context, Device, DrawMode, DrawProps, Image, ImageDrawProps,
    InterpreterCache, InterpreterSettings, SoftMask, interpret_page,
};
use hayro::hayro_syntax::page::Page;
use hayro::kurbo::{self, BezPath, Point};

/// A page's text in reading order, one character at a time, each with the box it is drawn in.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct PageText {
    /// The characters: the glyphs' text, a space where a gap parts two words and a line break
    /// after each line.
    pub chars: Vec<char>,
    /// Where each character is drawn, in points from the top-left corner of the page as
    /// displayed; a space or line break the engine added has an empty box at the end of the
    /// character before it.
    pub boxes: Vec<Rect>,
    /// Each line's characters (its line break excluded) and the box around them.
    pub lines: Vec<(Range<usize>, Rect)>,
    /// `chars` with accents folded, read once for every query that ignores them
    /// (RC-PDF-VIEWER-5.7).
    pub folded: Vec<char>,
}

impl PageText {
    /// Reads glyphs, in the order the page draws them, into lines and words.
    pub(crate) fn from_glyphs(glyphs: impl IntoIterator<Item = (String, Rect)>) -> Self {
        let mut text = Self::default();
        let mut line_start = 0;
        let mut line_box = Rect::NOTHING;
        let mut last: Option<Rect> = None;
        for (unicode, rect) in glyphs {
            let characters: Vec<char> = unicode.chars().filter(|c| !c.is_control()).collect();
            if characters.is_empty() || !rect.is_finite() {
                continue;
            }
            if let Some(previous) = last {
                let height = previous.height().max(rect.height()).max(1.0);
                let same_line = (previous.center().y - rect.center().y).abs() < height / 2.0
                    && rect.left() > previous.left() - height;
                if !same_line {
                    text.end_line(line_start, line_box);
                    line_start = text.chars.len();
                    line_box = Rect::NOTHING;
                } else if rect.left() - previous.right() > height * 0.15
                    && !text.chars.last().is_some_and(|c| c.is_whitespace())
                    && !characters.first().is_some_and(|c| c.is_whitespace())
                {
                    text.push(
                        ' ',
                        Rect::from_min_max(previous.right_top(), previous.right_bottom()),
                    );
                }
            }
            // A glyph that reads as several characters (a ligature) shares its box among them.
            let share = rect.width() / characters.len() as f32;
            for (at, character) in characters.iter().enumerate() {
                let left = rect.left() + share * at as f32;
                text.push(
                    *character,
                    Rect::from_x_y_ranges(left..=left + share, rect.y_range()),
                );
            }
            line_box = line_box.union(rect);
            last = Some(rect);
        }
        if !text.chars.is_empty() {
            text.end_line(line_start, line_box);
        }
        text.folded = text.chars.iter().map(|c| super::search::fold(*c)).collect();
        text
    }

    fn push(&mut self, character: char, rect: Rect) {
        self.chars.push(character);
        self.boxes.push(rect);
    }

    fn end_line(&mut self, start: usize, rect: Rect) {
        let end = self.chars.len();
        if end > start {
            self.lines.push((start..end, rect));
        }
        let corner = self.boxes.last().map_or(Pos2::ZERO, Rect::right_top);
        let bottom = self.boxes.last().map_or(Pos2::ZERO, Rect::right_bottom);
        self.push('\n', Rect::from_min_max(corner, bottom));
    }

    /// Whether the page has any text to find or select.
    pub(crate) fn is_blank(&self) -> bool {
        self.lines.is_empty()
    }

    /// The text of `range`.
    pub(crate) fn slice(&self, range: Range<usize>) -> String {
        self.chars
            .get(range.start.min(self.chars.len())..range.end.min(self.chars.len()))
            .unwrap_or_default()
            .iter()
            .collect()
    }

    /// The boxes of `range`, one for each line it covers, around its drawn characters.
    pub(crate) fn line_boxes(&self, range: Range<usize>) -> Vec<Rect> {
        self.lines
            .iter()
            .filter_map(|(line, _)| {
                let start = range.start.max(line.start);
                let end = range.end.min(line.end);
                (start < end).then(|| {
                    self.boxes
                        .get(start..end)
                        .unwrap_or_default()
                        .iter()
                        .fold(Rect::NOTHING, |all, rect| all.union(*rect))
                })
            })
            .filter(|rect| rect.width() > 0.0)
            .collect()
    }

    /// The caret nearest `point`: before the character whose middle is past it on the line
    /// closest to it, else at that line's end.
    pub(crate) fn caret_at(&self, point: Pos2) -> usize {
        let Some((line, _)) = self.lines.iter().min_by(|(_, a), (_, b)| {
            let distance = |rect: &Rect| {
                if rect.y_range().contains(point.y) {
                    0.0
                } else {
                    (rect.center().y - point.y).abs()
                }
            };
            distance(a).total_cmp(&distance(b))
        }) else {
            return 0;
        };
        line.clone()
            .find(|at| {
                self.boxes
                    .get(*at)
                    .is_some_and(|rect| rect.center().x > point.x)
            })
            .unwrap_or(line.end)
    }

    /// Whether `point` lies on a line of text.
    pub(crate) fn over_text(&self, point: Pos2) -> bool {
        self.lines.iter().any(|(_, rect)| rect.contains(point))
    }
}

/// Collects the glyphs a page draws, with their text and boxes.
#[derive(Default)]
struct Glyphs {
    found: Vec<(String, Rect)>,
}

impl<'a> Device<'a> for Glyphs {
    fn draw_path(&mut self, _: &BezPath, _: DrawProps<'a>, _: &DrawMode) {}
    fn push_clip_path(&mut self, _: &ClipPath) {}
    fn push_transparency_group(
        &mut self,
        _: f32,
        _: Option<SoftMask<'a>>,
        _: BlendMode,
        _: bool,
        _: bool,
    ) {
    }
    fn draw_glyph_run(&mut self, run: &GlyphRun<'_, 'a>, props: DrawProps<'a>, _: &DrawMode) {
        for glyph in run.glyphs() {
            let transform = props.transform * glyph.transform();
            let advance = match &**glyph {
                Glyph::Outline(outline) => outline.advance_width().unwrap_or(500.0),
                Glyph::Type3(shape) => shape.advance_width().unwrap_or(0.5),
            };
            // A glyph's box spans its advance and the font's usual descent and ascent, in
            // thousandths of the font size.
            let a = transform * Point::new(0.0, -200.0);
            let b = transform * Point::new(f64::from(advance), 800.0);
            let text = match glyph.as_unicode() {
                Some(BfString::Char(character)) => character.to_string(),
                Some(BfString::String(text)) => text,
                None => continue,
            };
            let rect =
                Rect::from_two_pos(pos2(a.x as f32, a.y as f32), pos2(b.x as f32, b.y as f32));
            self.found.push((text, rect));
        }
    }
    fn draw_image(&mut self, _: Image<'a, '_>, _: ImageDrawProps<'a>) {}
    fn pop_clip(&mut self) {}
    fn pop_transparency_group(&mut self) {}
}

/// Reads a page's text in points of the page as displayed (RC-PDF-VIEWER-2.2).
pub(crate) fn read_page_text(page: &Page<'_>) -> PageText {
    let (width, height) = page.render_dimensions();
    let cache = InterpreterCache::new();
    let mut context = Context::new(
        page.initial_transform(true).to_kurbo(),
        kurbo::Rect::new(0.0, 0.0, f64::from(width), f64::from(height)),
        &cache,
        page.xref(),
        InterpreterSettings::default(),
    );
    let mut glyphs = Glyphs::default();
    interpret_page(page, &mut context, &mut glyphs);
    PageText::from_glyphs(glyphs.found)
}

#[cfg(test)]
mod tests {
    use egui::{Rect, pos2};

    use super::PageText;

    fn glyph(text: &str, x: f32, y: f32) -> (String, Rect) {
        (
            text.to_owned(),
            Rect::from_min_max(pos2(x, y), pos2(x + 6.0, y + 10.0)),
        )
    }

    #[test]
    fn rc_pdf_viewer_2_2_glyphs_read_as_words_and_lines() {
        let page = PageText::from_glyphs([
            glyph("a", 0.0, 0.0),
            glyph("b", 6.0, 0.0),
            glyph("c", 20.0, 0.0),
            glyph("fi", 0.0, 20.0),
        ]);
        assert_eq!(page.chars.iter().collect::<String>(), "ab c\nfi\n");
        assert_eq!(page.lines.len(), 2);
        assert_eq!(page.caret_at(pos2(7.0, 4.0)), 1);
        assert_eq!(page.caret_at(pos2(100.0, 24.0)), 7);
        assert_eq!(page.line_boxes(0..7).len(), 2);
    }
}
