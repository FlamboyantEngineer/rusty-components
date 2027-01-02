//! A page's text layer: the Unicode of every glyph hayro draws, where it is drawn, read into lines
//! the find searches and the reader selects (RC-PDF-VIEWER-2.2).

use crate::common::part::slice_part;
use std::ops::Range;

use egui::emath::Rot2;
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

/// A glyph's text, its box in the frame of the line it stands on, and the angle that line runs at.
pub(crate) type PlacedGlyph = (String, Rect, Angle);

/// The angle a line of text runs at, clockwise on the page: none for one that runs to the right.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Angle(Option<Rot2>);

impl Angle {
    /// The angle of the direction (`x`, `y`) on the page.
    fn of(x: f64, y: f64) -> Self {
        let angle = y.atan2(x) as f32;
        // Less than a tenth of a degree is the rounding of a matrix.
        Self((angle.is_finite() && angle.abs() > 0.002).then(|| Rot2::from_angle(angle)))
    }

    /// `point` of the page in the frame of a line at this angle, where the line runs to the right.
    fn to_line(self, point: Pos2) -> Pos2 {
        self.0
            .map_or(point, |turn| (turn.inverse() * point.to_vec2()).to_pos2())
    }

    /// The box on the page around `rect` of a line's frame.
    fn to_page(self, rect: Rect) -> Rect {
        let Some(turn) = self.0 else {
            return rect;
        };
        let corners = [
            rect.left_top(),
            rect.right_top(),
            rect.left_bottom(),
            rect.right_bottom(),
        ];
        Rect::from_points(&corners.map(|corner| (turn * corner.to_vec2()).to_pos2()))
    }

    /// Whether two lines run the same way, to about a degree.
    fn is_near(self, other: Self) -> bool {
        let angle = |angle: Self| angle.0.map_or(0.0, Rot2::angle);
        let turned = (angle(self) - angle(other)).rem_euclid(std::f32::consts::TAU);
        turned.min(std::f32::consts::TAU - turned) < 0.02
    }
}

/// A page's text in reading order, one character at a time, each with the box it is drawn in.
#[derive(Clone, Debug, Default)]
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
    /// The angle each line runs at, by its place in `lines`.
    angles: Vec<Angle>,
    /// The characters folded as the find compares them, made for the first query that needs them.
    pub folds: super::search::Folds,
}

impl PageText {
    /// Reads glyphs, in the order the page draws them, into lines and words.
    #[cfg(test)]
    pub(crate) fn from_glyphs(glyphs: impl IntoIterator<Item = (String, Rect)>) -> Self {
        let level = |(text, rect)| (text, rect, Angle::default());
        Self::from_placed(glyphs.into_iter().map(level))
    }

    /// Reads glyphs, in the order the page draws them, into lines and words. What follows what on a
    /// line is told in the line's own frame, so text at any angle reads alike.
    pub(crate) fn from_placed(glyphs: impl IntoIterator<Item = PlacedGlyph>) -> Self {
        let mut text = Self::default();
        let mut line_start = 0;
        let mut line_box = Rect::NOTHING;
        let mut last: Option<(Rect, Angle)> = None;
        for (unicode, rect, angle) in glyphs {
            let characters: Vec<char> = unicode.chars().filter(|c| !c.is_control()).collect();
            if characters.is_empty() || !rect.is_finite() {
                continue;
            }
            // The line goes on at the angle it started at.
            let mut angle = angle;
            if let Some((previous, line_angle)) = last {
                let height = previous.height().max(rect.height()).max(1.0);
                let same_line = line_angle.is_near(angle)
                    && (previous.center().y - rect.center().y).abs() < height / 2.0
                    && rect.left() > previous.left() - height;
                if same_line {
                    angle = line_angle;
                }
                if !same_line {
                    text.end_line(line_start, line_box, line_angle);
                    line_start = text.chars.len();
                    line_box = Rect::NOTHING;
                } else if rect.left() - previous.right() > height * 0.15
                    && !text.chars.last().is_some_and(|c| c.is_whitespace())
                    && !characters.first().is_some_and(|c| c.is_whitespace())
                {
                    let end = Rect::from_min_max(previous.right_top(), previous.right_bottom());
                    text.push(' ', angle.to_page(end));
                }
            }
            // A glyph that reads as several characters (a ligature) shares its box among them.
            let share = rect.width() / characters.len() as f32;
            for (at, character) in characters.iter().enumerate() {
                let left = rect.left() + share * at as f32;
                let part = Rect::from_x_y_ranges(left..=left + share, rect.y_range());
                text.push(*character, angle.to_page(part));
            }
            line_box = line_box.union(angle.to_page(rect));
            last = Some((rect, angle));
        }
        if let Some((_, angle)) = last {
            text.end_line(line_start, line_box, angle);
        }
        text
    }

    fn push(&mut self, character: char, rect: Rect) {
        self.chars.push(character);
        self.boxes.push(rect);
    }

    fn end_line(&mut self, start: usize, rect: Rect, angle: Angle) {
        let end = self.chars.len();
        if end > start {
            self.lines.push((start..end, rect));
            self.angles.push(angle);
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
        slice_part(
            &self.chars,
            range.start.min(self.chars.len())..range.end.min(self.chars.len()),
        )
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
                    slice_part(&self.boxes, start..end)
                        .iter()
                        .fold(Rect::NOTHING, |all, rect| all.union(*rect))
                })
            })
            .filter(Rect::is_positive)
            .collect()
    }

    /// The caret nearest `point`: before the character whose middle is past it on the line
    /// closest to it, else at that line's end.
    pub(crate) fn caret_at(&self, point: Pos2) -> usize {
        // One that runs to the right reaches over the page's width; one at an angle only to what is
        // near it.
        let distance = |rect: &Rect, angle: &Angle| {
            if rect.contains(point) {
                -1.0
            } else if *angle != Angle::default() {
                rect.distance_to_pos(point)
            } else if rect.y_range().contains(point.y) {
                0.0
            } else {
                (rect.center().y - point.y).abs()
            }
        };
        let nearest =
            self.lines
                .iter()
                .zip(&self.angles)
                .min_by(|((_, a), turned_a), ((_, b), turned_b)| {
                    distance(a, turned_a).total_cmp(&distance(b, turned_b))
                });
        let Some(((line, _), angle)) = nearest else {
            return 0;
        };
        let along = |point: Pos2| angle.to_line(point).x;
        line.clone()
            .find(|at| {
                self.boxes
                    .get(*at)
                    .is_some_and(|rect| along(rect.center()) > along(point))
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
    found: Vec<PlacedGlyph>,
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
            let [along_x, along_y, ..] = transform.as_coeffs();
            let angle = Angle::of(along_x, along_y);
            let text = match glyph.as_unicode() {
                Some(BfString::Char(character)) => character.to_string(),
                Some(BfString::String(text)) => text,
                None => continue,
            };
            let placed = |at: Point| angle.to_line(pos2(at.x as f32, at.y as f32));
            let rect = Rect::from_two_pos(placed(a), placed(b));
            self.found.push((text, rect, angle));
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
    PageText::from_placed(glyphs.found)
}

#[cfg(test)]
mod tests {
    use egui::{Rect, pos2};

    use super::{Angle, PageText};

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

    // RC-PDF-VIEWER-2.2: text that runs up the page reads as one line, its words apart, and the
    // caret goes by the place along the line.
    #[test]
    fn rc_pdf_viewer_2_2_upright_text_reads_as_a_line() {
        let up = Angle::of(0.0, -1.0);
        // Glyph `place` of a line that starts at (50, 200) and runs up, in the line's own frame.
        let glyph = |text: &str, along: f32| {
            let low = up.to_line(pos2(50.0, 200.0 - along));
            let high = up.to_line(pos2(40.0, 194.0 - along));
            (text.to_owned(), Rect::from_two_pos(low, high), up)
        };
        let page = PageText::from_placed([
            glyph("S", 0.0),
            glyph("i", 6.0),
            glyph("z", 12.0),
            glyph("e", 18.0),
            glyph("B", 34.0),
        ]);
        assert_eq!(page.chars.iter().collect::<String>(), "Size B\n");
        assert_eq!(page.lines.len(), 1);
        assert_eq!(page.caret_at(pos2(45.0, 193.0)), 1);
        assert_eq!(page.caret_at(pos2(45.0, 150.0)), 6);
        let word = page.line_boxes(0..4);
        assert_eq!(word.len(), 1);
        let (height, width) = word
            .first()
            .map_or((0.0, 0.0), |rect| (rect.height(), rect.width()));
        assert!((height - 24.0).abs() < 0.1 && (width - 10.0).abs() < 0.1);
    }
}
