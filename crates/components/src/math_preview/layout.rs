//! Lays sanitized MathML out and paints it (RC-MATH-PREVIEW-1.1): MathML Core's presentation
//! elements with TeX's spacing rules, in the theme's type. Operators that stretch (fences,
//! radicals, over and under braces and bars) are drawn as strokes rather than glyphs, since egui
//! has no math font to stretch.

use std::{borrow::Cow, sync::Arc};

use egui::{
    Color32, FontFamily, FontId, Galley, Painter, Pos2, Rect, Shape, Stroke, Vec2,
    epaint::text::{FontsView, LayoutJob, TextFormat},
    pos2, vec2,
};

use super::markup::MathElement;
use crate::color::Rgba;
use crate::common::part::{slice_part, str_part};

/// Script sizes shrink by MathML's `scriptsizemultiplier`.
const SCRIPT_SCALE: f32 = 0.71;
/// Nothing shrinks below half the base size (`scriptminsize`), nor below 7 px.
const MIN_SCALE: f32 = 0.5;
/// TeX's x-height, in ems: the scripts' clearances come from it.
const X_HEIGHT: f32 = 0.431;

/// How much wider a letter is drawn, in ems, where no bold face has it: about what Geist's
/// semibold stems gain on the regular ones.
const SYNTHETIC_BOLD: f32 = 0.06;

/// Laid-out math. Its origin is the left end of its baseline; y grows downwards, so whatever
/// stands above the baseline has a negative y.
#[derive(Clone, Default)]
pub(crate) struct MathBox {
    pub width: f32,
    pub ascent: f32,
    pub descent: f32,
    /// How far an italic glyph leans past its advance: a superscript moves right by it.
    italic: f32,
    /// The box is a single glyph, whose scripts TeX places from fixed shifts.
    glyph: bool,
    /// The operator the box draws when it is an operator or one embellished with scripts.
    operator: Option<Operator>,
    /// For a glyph, how far its ink reaches below the baseline: negative for ink that stays
    /// above it, as an accent's does.
    ink_below: f32,
    items: Vec<Item>,
}

#[derive(Clone)]
enum Item {
    Text {
        at: Vec2,
        galley: Arc<Galley>,
    },
    Fill {
        rect: Rect,
        color: Color32,
    },
    Line {
        points: Vec<Pos2>,
        width: f32,
        color: Color32,
    },
}

impl MathBox {
    fn empty() -> Self {
        Self::default()
    }

    /// Draws `other` with its origin at `at`, growing this box to hold it.
    fn place(&mut self, other: Self, at: Vec2) {
        self.width = self.width.max(at.x + other.width);
        self.ascent = self.ascent.max(other.ascent - at.y);
        self.descent = self.descent.max(other.descent + at.y);
        self.items
            .extend(other.items.into_iter().map(|item| item.moved(at)));
    }

    /// Moves what the box draws, not the box.
    fn shift(&mut self, by: Vec2) {
        self.items = std::mem::take(&mut self.items)
            .into_iter()
            .map(|item| item.moved(by))
            .collect();
    }

    /// Appends `other` after this box on its baseline; a negative space goes back to the box's
    /// start at most.
    fn push(&mut self, other: Self) {
        let at = vec2(self.width, 0.0);
        let width = (self.width + other.width).max(0.0);
        self.italic = other.italic;
        self.place(other, at);
        self.width = width;
    }

    fn fill(&mut self, rect: Rect, color: Color32) {
        self.items.push(Item::Fill { rect, color });
    }

    fn line(&mut self, points: Vec<Pos2>, width: f32, color: Color32) {
        self.items.push(Item::Line {
            points,
            width,
            color,
        });
    }

    /// A table's rule from `from` to `to`, which `line` says is `dashed` or solid.
    fn rule(&mut self, [from, to]: [Pos2; 2], line: &str, (width, color): (f32, Color32)) {
        if line != "dashed" {
            self.line(vec![from, to], width, color);
            return;
        }
        // As a browser's `border: dashed`: dashes and gaps of about three times the width, a
        // dash at both ends.
        let dashes = ((to - from).length() / (width * 6.0))
            .ceil()
            .clamp(1.0, 500.0);
        let step = (to - from) / (dashes * 2.0 - 1.0);
        for dash in 0..dashes as u16 {
            let start = from + step * f32::from(dash) * 2.0;
            self.line(vec![start, start + step], width, color);
        }
    }

    /// The box's height, ascent and descent together.
    pub fn height(&self) -> f32 {
        self.ascent + self.descent
    }

    /// Paints the box with its baseline's left end at `origin`.
    /// How far the drawn letters reach past the width: an italic letter leans to the right of its
    /// advance.
    pub fn overhang(&self) -> f32 {
        let end = |item: &Item| match item {
            Item::Text { at, galley } => at.x + galley.mesh_bounds.max.x,
            Item::Fill { .. } | Item::Line { .. } => 0.0,
        };
        let drawn = self.items.iter().map(end).fold(0.0, f32::max);
        (drawn - self.width).max(0.0)
    }

    pub fn paint(&self, painter: &Painter, origin: Pos2) {
        for item in &self.items {
            match item {
                Item::Text { at, galley } => {
                    painter.galley(origin + *at, galley.clone(), Color32::PLACEHOLDER);
                }
                Item::Fill { rect, color } => {
                    painter.rect_filled(rect.translate(origin.to_vec2()), 0.0, *color);
                }
                Item::Line {
                    points,
                    width,
                    color,
                } => {
                    let points = points
                        .iter()
                        .map(|point| *point + origin.to_vec2())
                        .collect();
                    painter.add(Shape::line(points, Stroke::new(*width, *color)));
                }
            }
        }
    }
}

impl Item {
    fn moved(self, by: Vec2) -> Self {
        match self {
            Self::Text { at, galley } => Self::Text {
                at: at + by,
                galley,
            },
            Self::Fill { rect, color } => Self::Fill {
                rect: rect.translate(by),
                color,
            },
            Self::Line {
                points,
                width,
                color,
            } => Self::Line {
                points: points.into_iter().map(|point| point + by).collect(),
                width,
                color,
            },
        }
    }
}

/// The colors math draws in.
#[derive(Clone, Copy)]
pub(crate) struct MathColors {
    pub text: Color32,
    /// The page's ground, which text on a ground the source names is drawn in where it reads
    /// better there than `text`.
    pub canvas: Color32,
    pub danger: Color32,
}

impl MathColors {
    /// The color of text on `ground`: `text`, or the page's ground where that contrasts more.
    fn text_on(self, ground: Color32) -> Color32 {
        let ground = self.canvas.blend(ground);
        crate::common::better_ink(ground, self.text, self.canvas)
    }
}

/// How the current element is set: its size, style and color.
#[derive(Clone)]
struct Style {
    /// The size at script level 0.
    base: f32,
    /// A `mathsize` factor.
    scale: f32,
    level: u8,
    display: bool,
    color: Color32,
    /// The source names `color`; a ground it names then leaves it (RC-MATH-PREVIEW-1.7).
    named: bool,
    bold: FontFamily,
}

impl Style {
    /// The current em: the base size shrunk by the script level.
    fn em(&self) -> f32 {
        let shrunk = SCRIPT_SCALE.powi(i32::from(self.level)).max(MIN_SCALE);
        (self.base * shrunk * self.scale).max(7.0)
    }

    fn script(&self, levels: u8) -> Self {
        Self {
            level: self.level.saturating_add(levels),
            display: false,
            ..self.clone()
        }
    }

    /// The text family that draws `variant`.
    fn family(&self, variant: Variant) -> FontFamily {
        match variant {
            Variant::Bold | Variant::BoldItalic => self.bold.clone(),
            Variant::Monospace => FontFamily::Monospace,
            Variant::Upright | Variant::Italic => FontFamily::Proportional,
        }
    }

    /// The fraction rule's thickness, and the base of TeX's other clearances.
    fn rule(&self) -> f32 {
        (self.em() * 0.05).max(1.0)
    }
}

/// The style an operator draws in: that of its row, in a color of its own.
fn colored<'s>(element: &MathElement, style: &'s Style) -> Cow<'s, Style> {
    match element.attribute("mathcolor").and_then(parse_color) {
        Some(color) => Cow::Owned(Style {
            color,
            named: true,
            ..style.clone()
        }),
        None => Cow::Borrowed(style),
    }
}

/// The families math draws in beside the theme's proportional and monospace ones.
pub(crate) struct MathFaces {
    /// Bold letters.
    pub bold: FontFamily,
    /// Script, Fraktur, double-struck and bold Greek letters, where the theme has installed them.
    pub letters: Option<FontFamily>,
    /// Lets the layout try what the host draws missing glyphs with; a host that wants a panic for
    /// them must not be asked.
    pub probes: bool,
}

/// Lays `math` out at `size`, the type size of level 0, in the theme's type and `faces`.
pub(crate) fn layout_math(
    fonts: &mut FontsView<'_>,
    math: &MathElement,
    size: f32,
    faces: MathFaces,
    colors: MathColors,
) -> MathBox {
    let style = Style {
        base: size,
        scale: 1.0,
        level: 0,
        display: math.attribute("display") == Some("block"),
        color: colors.text,
        named: false,
        bold: faces.bold,
    };
    let mut layout = Layout {
        fonts,
        colors,
        letters: faces.letters,
        probes: faces.probes,
    };
    layout.element(math, &style)
}

struct Layout<'f, 'v> {
    fonts: &'f mut FontsView<'v>,
    colors: MathColors,
    /// The math letters' family (see [`MathFaces::letters`]).
    letters: Option<FontFamily>,
    /// Letters the fonts lack may be tried (see [`MathFaces::probes`]).
    probes: bool,
}

impl Layout<'_, '_> {
    /// Lays an element out, after the attributes any element takes: `mathcolor`,
    /// `mathbackground`, `displaystyle`, `scriptlevel` and `mathsize`.
    fn element(&mut self, element: &MathElement, inherited: &Style) -> MathBox {
        let mut style = colored(element, inherited).into_owned();
        match element.attribute("displaystyle") {
            Some("true") => style.display = true,
            Some("false") => style.display = false,
            _ => {}
        }
        if let Some(level) = element.attribute("scriptlevel") {
            style.level = script_level(level, style.level);
        }
        if let Some(size) = element.attribute("mathsize")
            && let Some(factor) = scale_factor(size)
        {
            style.scale = (style.scale * factor).clamp(MIN_SIZE_FACTOR, MAX_SIZE_FACTOR);
        }
        let ground = element.attribute("mathbackground").and_then(parse_color);
        if let Some(ground) = ground.filter(|_| !style.named) {
            style.color = self.colors.text_on(ground);
        }
        let mut laid = self.content(element, &style);
        if let Some(color) = ground {
            let rect = Rect::from_min_max(pos2(0.0, -laid.ascent), pos2(laid.width, laid.descent));
            laid.items.insert(0, Item::Fill { rect, color });
        }
        laid
    }

    fn content(&mut self, element: &MathElement, style: &Style) -> MathBox {
        let children: Vec<&MathElement> = element.elements().collect();
        match element.name() {
            "mi" => self.identifier(element, style),
            "mn" => self.token(&token_text(element), style, Variant::Upright),
            "mtext" => self.token(
                &token_text(element),
                style,
                variant(element, Variant::Upright),
            ),
            "ms" => self.token(
                &format!("\"{}\"", token_text(element)),
                style,
                Variant::Upright,
            ),
            "mo" => self.operator(element, style, None),
            "mspace" => space(element, style),
            "mfrac" => self.fraction(element, &children, style),
            "msqrt" => {
                let inner = self.row(&children, style);
                Self::radical(inner, None, style)
            }
            "mroot" => {
                let inner = self.child(&children, 0, style);
                let index = children.get(1).map(|index| {
                    self.element(
                        index,
                        &Style {
                            level: style.level.saturating_add(2),
                            display: false,
                            ..style.clone()
                        },
                    )
                });
                Self::radical(inner, index, style)
            }
            "msub" | "msup" | "msubsup" => self.scripts(element.name(), &children, style),
            "munder" | "mover" | "munderover" => self.limits(element, &children, style),
            "mmultiscripts" => self.multiscripts(&children, style),
            "mtable" => self.table(element, &children, style),
            "mphantom" => {
                let mut laid = self.row(&children, style);
                laid.items.clear();
                laid
            }
            "mpadded" => {
                let laid = self.row(&children, style);
                padded(element, laid, style)
            }
            "menclose" => {
                let laid = self.row(&children, style);
                enclose(element, laid, style)
            }
            "merror" => {
                let error = Style {
                    color: self.colors.danger,
                    named: true,
                    ..style.clone()
                };
                let laid = self.row(&children, &error);
                framed(laid, error.em() * 0.1, error.color)
            }
            "semantics" => children
                .first()
                .map_or_else(MathBox::empty, |first| self.element(first, style)),
            "annotation" | "mprescripts" | "none" => MathBox::empty(),
            _ => self.row(&children, style),
        }
    }

    fn child(&mut self, children: &[&MathElement], index: usize, style: &Style) -> MathBox {
        children
            .get(index)
            .map_or_else(MathBox::empty, |child| self.element(child, style))
    }

    /// An `mrow` and every element that lays its children out as one: operators take their
    /// spacing, and stretchy fences grow to the tallest of the rest.
    fn row(&mut self, children: &[&MathElement], style: &Style) -> MathBox {
        let mut laid: Vec<Option<MathBox>> = Vec::with_capacity(children.len());
        let count = children.len();
        let mut stretched = Vec::new();
        for (index, child) in children.iter().enumerate() {
            let position = match (index, count) {
                (_, 1) => Position::Alone,
                (0, _) => Position::First,
                (i, n) if i + 1 == n => Position::Last,
                _ => Position::Middle,
            };
            if child.name() == "mo" && stretches_vertically(child) {
                stretched.push((index, position));
                laid.push(None);
            } else if child.name() == "mo" {
                laid.push(Some(self.operator(
                    child,
                    &colored(child, style),
                    Some(position),
                )));
            } else {
                laid.push(Some(self.element(child, style)));
            }
        }
        let (ascent, descent) = laid
            .iter()
            .flatten()
            .fold((0.0_f32, 0.0_f32), |(a, d), laid| {
                (a.max(laid.ascent), d.max(laid.descent))
            });
        for (index, position) in stretched {
            let (Some(&child), Some(slot)) = (children.get(index), laid.get_mut(index)) else {
                continue;
            };
            let target = (ascent > 0.0 || descent > 0.0).then_some((ascent, descent));
            let style = &colored(child, style);
            let mut fence = self.operator(child, style, Some(position));
            if let Some(target) = target {
                fence = self.stretch(child, fence, target, style);
            }
            *slot = Some(fence);
        }
        let mut row = MathBox::empty();
        let single = (count == 1)
            .then(|| laid.first().and_then(Option::as_ref))
            .flatten()
            .map(|only| (only.glyph, only.operator));
        for laid in laid.into_iter().flatten() {
            row.push(laid);
        }
        if let Some((glyph, operator)) = single {
            row.glyph = glyph;
            row.operator = operator;
        }
        row
    }

    fn identifier(&mut self, element: &MathElement, style: &Style) -> MathBox {
        let text = token_text(element);
        let single = text.chars().count() == 1;
        let automatic = if single && text.chars().all(auto_italic) {
            Variant::Italic
        } else {
            Variant::Upright
        };
        let variant = variant(element, automatic);
        let mut laid = self.token(&text, style, variant);
        laid.glyph = single;
        laid
    }

    /// How `c` draws: the letter, the style it names, and whether the math letters' family draws
    /// it rather than the text's fonts.
    fn letter(&mut self, c: char, em: f32) -> (char, Option<Variant>, bool) {
        if c.is_ascii() {
            return (c, None, false);
        }
        // The parser adds the place of the bold digammas to the letter instead of the distance.
        let c = match c {
            '\u{1dba6}' => '\u{1d7ca}',
            '\u{1dba7}' => '\u{1d7cb}',
            c => c,
        };
        if (ornate(c) || bold_greek(c)) && self.has_letter(c, em) {
            return (c, Some(Variant::Upright), true);
        }
        if ornate(c) && self.draws(c, em) {
            return (c, Some(Variant::Upright), false);
        }
        let (letter, styled) = plain_letter(c);
        if self.has_letter(letter, em) && !self.text_has(letter, em) {
            return (letter, styled, true);
        }
        let letter = match letter {
            '\u{a0}' => ' ',
            letter if self.draws(letter, em) => letter,
            letter => common_form(letter),
        };
        (letter, styled, false)
    }

    /// A run of text: math alphanumerics drawn as themselves where a font has them, and as the
    /// letters they style elsewhere, in the family that has every glyph.
    fn token(&mut self, text: &str, style: &Style, mut variant: Variant) -> MathBox {
        // The letters of the math family stand in runs of their own, with their variant.
        let mut runs: Vec<(String, Option<Variant>)> = Vec::new();
        for c in text.chars() {
            if matches!(c, '\u{2061}'..='\u{2064}') {
                continue;
            }
            let (letter, styled, from_math) = self.letter(c, style.em());
            let styled = styled.unwrap_or(variant);
            if !from_math {
                variant = styled;
            }
            let own = from_math.then_some(styled);
            match runs.last_mut() {
                Some((run, last)) if *last == own => run.push(letter),
                _ => runs.push((letter.to_string(), own)),
            }
        }
        let mut laid: Option<MathBox> = None;
        for (run, own) in runs {
            let next = if let (Some(own), Some(family)) = (own, self.letters.clone()) {
                self.run(run, style, own, [family.clone(), family])
            } else {
                let families = [style.family(variant), FontFamily::Proportional];
                self.run(run, style, variant, families)
            };
            if let Some(laid) = &mut laid {
                let below = laid.ink_below.max(next.ink_below);
                laid.push(next);
                laid.ink_below = below;
            } else {
                laid = Some(next);
            }
        }
        laid.unwrap_or_default()
    }

    /// `text` in one `family` and variant, made bold by hand where a bold one draws the glyphs of
    /// its `regular` family.
    fn run(
        &mut self,
        text: String,
        style: &Style,
        variant: Variant,
        [family, regular]: [FontFamily; 2],
    ) -> MathBox {
        let em = style.em();
        let italic = matches!(variant, Variant::Italic | Variant::BoldItalic);
        let galley = self.letters(text.clone(), family, em, italic, style.color);
        let bold = matches!(variant, Variant::Bold | Variant::BoldItalic);
        let thicken = if bold {
            let regular = self.letters(text, regular, em, italic, style.color);
            if same_glyphs(&galley, &regular) {
                em * SYNTHETIC_BOLD
            } else {
                0.0
            }
        } else {
            0.0
        };
        let (baseline, ink_top, ink_bottom) = ink(&galley);
        MathBox {
            width: galley.size().x + thicken,
            ascent: (baseline - ink_top).max(0.0),
            descent: (ink_bottom - baseline).max(0.0),
            italic: if italic { em * 0.08 } else { 0.0 },
            glyph: true,
            operator: None,
            ink_below: ink_bottom - baseline,
            items: Self::thickened(&galley, baseline, thicken),
        }
    }

    /// `text` on one line in `family`, or in the monospace family where that alone has its glyphs.
    fn letters(
        &mut self,
        text: String,
        family: FontFamily,
        em: f32,
        italics: bool,
        color: Color32,
    ) -> Arc<Galley> {
        let mut font_id = FontId::new(em, family);
        let monospace = FontId::new(em, FontFamily::Monospace);
        if !self.fonts.has_glyphs(&font_id, &text) && self.fonts.has_glyphs(&monospace, &text) {
            font_id = monospace;
        }
        let format = TextFormat {
            font_id,
            color,
            italics,
            ..TextFormat::default()
        };
        let mut job = LayoutJob::single_section(text, format);
        job.wrap.max_width = f32::INFINITY;
        self.fonts.layout_job(job)
    }

    /// Whether the math letters' family has `c`.
    fn has_letter(&mut self, c: char, em: f32) -> bool {
        self.letters.as_ref().is_some_and(|family| {
            let font = FontId::new(em, family.clone());
            self.fonts.has_glyph(&font, c)
        })
    }

    /// Whether the text's fonts have `c`.
    fn text_has(&mut self, c: char, em: f32) -> bool {
        [FontFamily::Proportional, FontFamily::Monospace]
            .into_iter()
            .any(|family| self.fonts.has_glyph(&FontId::new(em, family), c))
    }

    /// Whether the fonts draw `c`, or what the host draws missing glyphs with (a browser, on the
    /// web) does: anything else comes out as the glyph of an unassigned character.
    fn draws(&mut self, c: char, em: f32) -> bool {
        const UNASSIGNED: char = '\u{378}';
        if c.is_ascii() {
            return true;
        }
        let font = FontId::new(em, FontFamily::Proportional);
        if self.text_has(c, em) {
            return true;
        }
        if !self.probes {
            return false;
        }
        let mut alone = |c: char| {
            let color = Color32::PLACEHOLDER;
            self.fonts
                .layout_no_wrap(c.to_string(), font.clone(), color)
        };
        let (drawn, missing) = (alone(c), alone(UNASSIGNED));
        drawn.size().x > 0.0 && !same_glyphs(&drawn, &missing)
    }

    /// `galley` drawn `thicken` wider in copies a physical pixel apart, as a browser makes up the
    /// bold weight a font lacks; once when `thicken` is 0.
    fn thickened(galley: &Arc<Galley>, baseline: f32, thicken: f32) -> Vec<Item> {
        let steps = (thicken * galley.pixels_per_point).ceil().max(0.0);
        (0..=steps as usize)
            .map(|step| Item::Text {
                at: vec2(thicken * step as f32 / steps.max(1.0), -baseline),
                galley: Arc::clone(galley),
            })
            .collect()
    }

    /// An operator, spaced by its form in its row (RC-MATH-PREVIEW-1.1): relations and binary
    /// operators take TeX's thick and medium spaces outside scripts, large operators grow in
    /// display style and center on the math axis.
    fn operator(
        &mut self,
        element: &MathElement,
        style: &Style,
        position: Option<Position>,
    ) -> MathBox {
        let text = token_text(element);
        let text = if text == "-" {
            "\u{2212}".to_owned()
        } else {
            text
        };
        let mut operator = Operator::of(&text, element);
        let em = style.em();
        let mut size = style.clone();
        // Geist's big operators are letter-sized; TeX's display forms are about twice that.
        if operator.large {
            size.scale *= match (style.display, is_integral(&text)) {
                (true, true) => 2.2,
                (true, false) => 1.9,
                (false, true) => 1.5,
                (false, false) => 1.3,
            };
        }
        let mut laid = self.token(&text, &size, variant(element, Variant::Upright));
        if operator.large {
            let axis = self.axis(style);
            let middle = (laid.ascent - laid.descent) / 2.0;
            let shift = middle - axis;
            laid.shift(vec2(0.0, shift));
            laid.ascent -= shift;
            laid.descent += shift;
            if is_integral(&text) {
                laid.italic = em * 0.2;
            }
        }
        let unary = matches!(position, Some(Position::First | Position::Alone))
            || (operator.kind == OperatorKind::Binary && position == Some(Position::Last));
        let (mut left, mut right) =
            if style.level > 0 || (unary && operator.kind == OperatorKind::Binary) {
                (0.0, 0.0)
            } else {
                operator.spacing()
            };
        if operator.kind == OperatorKind::Relation && unary {
            left = 0.0;
        }
        if let Some(lspace) = element.attribute("lspace").and_then(|v| length(v, style)) {
            left = lspace / em;
        }
        if let Some(rspace) = element.attribute("rspace").and_then(|v| length(v, style)) {
            right = rspace / em;
        }
        let mut spaced = MathBox::empty();
        spaced.width = left * em;
        spaced.push(laid);
        spaced.width += right * em;
        spaced.glyph = true;
        operator.left = left * em;
        spaced.operator = Some(operator);
        spaced
    }

    /// A stretchy fence grown to cover `target` (ascent, descent), symmetric about the axis.
    fn stretch(
        &mut self,
        element: &MathElement,
        natural: MathBox,
        (ascent, descent): (f32, f32),
        style: &Style,
    ) -> MathBox {
        let text = token_text(element);
        let em = style.em();
        let axis = self.axis(style);
        let half = (ascent - axis).max(descent + axis);
        let mut height = half * 2.0 + em * 0.1;
        if let Some(min) = element.attribute("minsize").and_then(|v| rise(v, style)) {
            height = height.max(min);
        }
        if let Some(max) = element.attribute("maxsize").and_then(|v| rise(v, style)) {
            height = height.min(max);
        }
        let Some(shape) = Fence::of(&text) else {
            return natural;
        };
        if height <= natural.height() * 1.15 {
            return natural;
        }
        let spacing = natural.operator.map_or(0.0, |operator| operator.left);
        let right_spacing = (natural.width
            - spacing
            - natural
                .items
                .iter()
                .find_map(|item| match item {
                    Item::Text { galley, .. } => Some(galley.size().x),
                    Item::Fill { .. } | Item::Line { .. } => None,
                })
                .unwrap_or(0.0))
        .max(0.0);
        let width = (em * 0.32 + height * 0.06).min(em * 0.75);
        let top = -axis - height / 2.0;
        let bottom = -axis + height / 2.0;
        let stroke = (em * 0.07).max(1.0);
        let mut laid = MathBox {
            width: spacing + width + right_spacing,
            ascent: -top,
            descent: bottom.max(0.0),
            ..MathBox::default()
        };
        for points in shape.strokes(width, top, bottom) {
            let points = points
                .into_iter()
                .map(|point| point + vec2(spacing, 0.0))
                .collect();
            laid.line(points, stroke, style.color);
        }
        laid
    }

    /// The math axis, where fraction rules and centered operators sit: the middle of a plus.
    fn axis(&mut self, style: &Style) -> f32 {
        let plus = self.token("+", style, Variant::Upright);
        if plus.height() > 0.0 {
            (plus.ascent - plus.descent) / 2.0
        } else {
            style.em() * 0.25
        }
    }

    fn fraction(
        &mut self,
        element: &MathElement,
        children: &[&MathElement],
        style: &Style,
    ) -> MathBox {
        let inner = if style.display {
            Style {
                display: false,
                ..style.clone()
            }
        } else {
            style.script(1)
        };
        let numerator = self.child(children, 0, &inner);
        let denominator = self.child(children, 1, &inner);
        let em = style.em();
        let axis = self.axis(style);
        let thickness = element
            .attribute("linethickness")
            .map_or(style.rule(), |value| {
                length(value, style).unwrap_or(style.rule())
            })
            .clamp(0.0, MAX_RULE * em);
        let (mut up, mut down) = if style.display {
            (0.677 * em, 0.686 * em)
        } else {
            (0.394 * em, 0.345 * em)
        };
        if thickness > 0.0 {
            let clearance = if style.display {
                3.0 * thickness
            } else {
                thickness
            };
            up = up.max(axis + thickness / 2.0 + clearance + numerator.descent);
            down = down.max(denominator.ascent - axis + thickness / 2.0 + clearance);
        } else {
            let clearance = if style.display {
                7.0 * style.rule()
            } else {
                3.0 * style.rule()
            };
            let gap = (up - numerator.descent) - (denominator.ascent - down);
            if gap < clearance {
                up += (clearance - gap) / 2.0;
                down += (clearance - gap) / 2.0;
            }
        }
        let pad = em * 0.12;
        let inner_width = numerator.width.max(denominator.width);
        let width = inner_width + pad * 2.0;
        let mut laid = MathBox {
            width,
            ..MathBox::default()
        };
        let numerator_x = (width - numerator.width) / 2.0;
        let denominator_x = (width - denominator.width) / 2.0;
        laid.place(numerator, vec2(numerator_x, -up));
        laid.place(denominator, vec2(denominator_x, down));
        if thickness > 0.0 {
            let rect = Rect::from_min_max(
                pos2(pad / 2.0, -axis - thickness / 2.0),
                pos2(width - pad / 2.0, -axis + thickness / 2.0),
            );
            laid.fill(rect, style.color);
        }
        laid
    }

    fn radical(inner: MathBox, index: Option<MathBox>, style: &Style) -> MathBox {
        let em = style.em();
        let rule = style.rule();
        let gap = if style.display {
            rule + X_HEIGHT * em / 4.0
        } else {
            rule * 1.25
        };
        let sign = em * 0.6;
        let top = -(inner.ascent + gap + rule / 2.0);
        let bottom = inner.descent.max(0.0) + em * 0.05;
        let lead = index
            .as_ref()
            .map_or(0.0, |index| (index.width - em * 0.3).max(0.0));
        let mut laid = MathBox {
            width: lead + sign + inner.width + em * 0.12,
            ..MathBox::default()
        };
        let hook = (bottom - top).min(em * 0.9);
        let points = vec![
            pos2(lead + em * 0.04, bottom - hook * 0.42),
            pos2(lead + em * 0.16, bottom - hook * 0.5),
            pos2(lead + em * 0.34, bottom),
            pos2(lead + sign - em * 0.02, top),
            pos2(lead + sign + inner.width + em * 0.08, top),
        ];
        laid.line(points, rule, style.color);
        laid.line(
            vec![
                pos2(lead + em * 0.17, bottom - hook * 0.47),
                pos2(lead + em * 0.33, bottom - em * 0.06),
            ],
            rule * 1.6,
            style.color,
        );
        laid.ascent = -top + rule;
        laid.descent = bottom;
        laid.place(inner, vec2(lead + sign, 0.0));
        if let Some(index) = index {
            let raise = bottom - (bottom - top) * 0.55 - index.descent;
            let x = lead + em * 0.42 - index.width;
            laid.place(index, vec2(x, raise));
        }
        laid
    }

    fn scripts(&mut self, name: &str, children: &[&MathElement], style: &Style) -> MathBox {
        let base = self.child(children, 0, style);
        let script = style.script(1);
        let (sub, sup) = match name {
            "msub" => (Some(self.child(children, 1, &script)), None),
            "msup" => (None, Some(self.child(children, 1, &script))),
            _ => (
                Some(self.child(children, 1, &script)),
                Some(self.child(children, 2, &script)),
            ),
        };
        Self::attach(base, sub, sup, style)
    }

    /// Scripts beside a base, by TeX's rules for the shifts and the gap between them.
    fn attach(base: MathBox, sub: Option<MathBox>, sup: Option<MathBox>, style: &Style) -> MathBox {
        let em = style.em();
        let script_em = style.script(1).em();
        let rule = style.rule();
        let x_height = X_HEIGHT * em;
        let mut up = if base.glyph {
            0.0
        } else {
            base.ascent - 0.386 * script_em
        };
        let mut down = if base.glyph {
            0.0
        } else {
            base.descent + 0.05 * script_em
        };
        if let Some(sup) = &sup {
            let shift = if style.display { 0.413 } else { 0.363 } * em;
            up = up.max(shift).max(sup.descent + x_height / 4.0);
        }
        if let Some(sub) = &sub {
            let shift = if sup.is_some() { 0.247 } else { 0.15 } * em;
            down = down.max(shift);
            if sup.is_none() {
                down = down.max(sub.ascent - x_height * 0.8);
            }
        }
        if let (Some(sub), Some(sup)) = (&sub, &sup) {
            let gap = (up - sup.descent) - (sub.ascent - down);
            if gap < 4.0 * rule {
                down += 4.0 * rule - gap;
                let lift = x_height * 0.8 - (up - sup.descent);
                if lift > 0.0 {
                    up += lift;
                    down -= lift;
                }
            }
        }
        let operator = base.operator;
        let base_width = base.width;
        let italic = base.italic;
        let mut laid = MathBox::empty();
        laid.push(base);
        let after = em * 0.05;
        let mut width = base_width;
        if let Some(sup) = sup {
            width = width.max(base_width + italic + sup.width);
            laid.place(sup, vec2(base_width + italic, -up));
        }
        if let Some(sub) = sub {
            let x = base_width
                - if operator.is_some_and(|op| op.large) {
                    italic
                } else {
                    0.0
                };
            width = width.max(x + sub.width);
            laid.place(sub, vec2(x, down));
        }
        laid.width = width + after;
        laid.operator = operator;
        laid
    }

    fn limits(
        &mut self,
        element: &MathElement,
        children: &[&MathElement],
        style: &Style,
    ) -> MathBox {
        let base_element = children.first().copied();
        let base_operator = base_element.and_then(embellished_operator);
        let movable = base_operator.is_some_and(|op| {
            let operator = Operator::of(&token_text(op), op);
            operator.movable_limits
        });
        let (under_index, over_index) = match element.name() {
            "munder" => (Some(1), None),
            "mover" => (None, Some(1)),
            _ => (Some(1), Some(2)),
        };
        if movable && !style.display {
            let base = self.child(children, 0, style);
            let script = style.script(1);
            let sub = under_index.map(|index| self.child(children, index, &script));
            let sup = over_index.map(|index| self.child(children, index, &script));
            return Self::attach(base, sub, sup, style);
        }
        let base = self.child(children, 0, style);
        let em = style.em();
        let over_accent = element.attribute("accent").map_or_else(
            || {
                over_index
                    .and_then(|i| children.get(i))
                    .is_some_and(|c| is_accent(c))
            },
            |value| value == "true",
        );
        let under_accent = element.attribute("accentunder").map_or_else(
            || {
                under_index
                    .and_then(|i| children.get(i))
                    .is_some_and(|c| is_accent(c))
            },
            |value| value == "true",
        );
        let script_style = |accent: bool| {
            if accent {
                style.clone()
            } else {
                style.script(1)
            }
        };
        let over = over_index
            .and_then(|i| children.get(i))
            .map(|child| self.over_under(child, &script_style(over_accent), base.width));
        let under = under_index
            .and_then(|i| children.get(i))
            .map(|child| self.over_under(child, &script_style(under_accent), base.width));
        let width = [
            Some(base.width),
            over.as_ref().map(|o| o.width),
            under.as_ref().map(|u| u.width),
        ]
        .into_iter()
        .flatten()
        .fold(0.0_f32, f32::max);
        let mut laid = MathBox {
            width,
            ..MathBox::default()
        };
        let base_ascent = base.ascent;
        let base_descent = base.descent;
        let base_operator = base.operator;
        let slant = base.italic;
        let base_x = (width - base.width) / 2.0;
        laid.place(base, vec2(base_x, 0.0));
        if let Some(over) = over {
            let gap = if over_accent { em * 0.06 } else { em * 0.15 };
            let x = (width - over.width) / 2.0 + slant / 2.0;
            let y = -(base_ascent + gap + over.descent);
            laid.place(over, vec2(x, y));
        }
        if let Some(under) = under {
            let gap = if under_accent { em * 0.06 } else { em * 0.15 };
            let x = (width - under.width) / 2.0 - slant / 2.0;
            let y = base_descent + gap + under.ascent;
            laid.place(under, vec2(x, y));
        }
        laid.operator = base_operator;
        laid
    }

    /// A script over or under a base: a bar, brace or arrow that stretches across the base, or
    /// the script as it is.
    fn over_under(&mut self, element: &MathElement, style: &Style, across: f32) -> MathBox {
        let text = if matches!(element.name(), "mo" | "mi") {
            token_text(element)
        } else {
            String::new()
        };
        let em = style.em();
        let rule = style.rule();
        match text.as_str() {
            "\u{203e}" | "\u{af}" | "_" | "\u{2015}" | "\u{2212}" => {
                let mut laid = MathBox {
                    width: across,
                    ascent: rule,
                    ..MathBox::default()
                };
                laid.fill(
                    Rect::from_min_max(pos2(0.0, -rule), pos2(across, 0.0)),
                    style.color,
                );
                laid
            }
            "\u{23de}" | "\u{23df}" => {
                let height = em * 0.3;
                let mut laid = MathBox {
                    width: across,
                    ascent: height,
                    ..MathBox::default()
                };
                let points = brace_horizontal(across, -height, 0.0, text == "\u{23df}");
                laid.line(points, (em * 0.07).max(1.0), style.color);
                laid
            }
            "\u{2192}" | "\u{2190}" | "\u{2194}" | "\u{27f6}" | "\u{27f5}" if across > em * 0.9 => {
                let height = em * 0.3;
                let mut laid = MathBox {
                    width: across,
                    ascent: height,
                    ..MathBox::default()
                };
                let y = -height / 2.0;
                let stroke = (em * 0.06).max(1.0);
                let head = height / 2.0;
                laid.line(vec![pos2(0.0, y), pos2(across, y)], stroke, style.color);
                if matches!(text.as_str(), "\u{2192}" | "\u{2194}" | "\u{27f6}") {
                    laid.line(
                        vec![
                            pos2(across - head, y - head),
                            pos2(across, y),
                            pos2(across - head, y + head),
                        ],
                        stroke,
                        style.color,
                    );
                }
                if matches!(text.as_str(), "\u{2190}" | "\u{2194}" | "\u{27f5}") {
                    laid.line(
                        vec![pos2(head, y - head), pos2(0.0, y), pos2(head, y + head)],
                        stroke,
                        style.color,
                    );
                }
                laid
            }
            _ if is_accent(element) => self.accent(&text, style),
            _ => self.element(element, style),
        }
    }

    /// An accent glyph set down on the baseline, so it sits just over its base: the modifier
    /// forms of `^` and `~`, which are made to sit over letters, and arrows at script size.
    fn accent(&mut self, text: &str, style: &Style) -> MathBox {
        let em = style.em();
        let modifier = match text {
            "^" => "\u{2c6}",
            "~" => "\u{2dc}",
            other => other,
        };
        let usable = self
            .fonts
            .has_glyphs(&FontId::new(em, FontFamily::Proportional), modifier);
        let glyph = if usable { modifier } else { text };
        let arrow = matches!(glyph, "\u{2192}" | "\u{20d7}");
        let accent_style = if arrow {
            style.script(1)
        } else {
            style.clone()
        };
        let mut laid = self.token(glyph, &accent_style, Variant::Upright);
        let lift = laid.ink_below;
        laid.shift(vec2(0.0, -lift));
        laid.ascent += lift;
        laid.descent = 0.0;
        laid
    }

    fn multiscripts(&mut self, children: &[&MathElement], style: &Style) -> MathBox {
        let script = style.script(1);
        let base = self.child(children, 0, style);
        let split = children
            .iter()
            .position(|child| child.name() == "mprescripts")
            .unwrap_or(children.len());
        let pairs = |layout: &mut Self, from: &[&MathElement]| -> Vec<(MathBox, MathBox)> {
            from.chunks(2)
                .map(|pair| {
                    let sub = layout.child(pair, 0, &script);
                    let sup = layout.child(pair, 1, &script);
                    (sub, sup)
                })
                .collect()
        };
        let post = pairs(self, slice_part(children, 1..split));
        let pre = pairs(self, slice_part(children, split + 1..));
        let metrics = MathBox {
            ascent: base.ascent,
            descent: base.descent,
            glyph: base.glyph,
            ..MathBox::default()
        };
        let mut laid = MathBox::empty();
        for (sub, sup) in pre {
            laid.push(Self::attach(metrics.clone(), Some(sub), Some(sup), style));
        }
        laid.push(base);
        for (sub, sup) in post {
            laid.push(Self::attach(metrics.clone(), Some(sub), Some(sup), style));
        }
        laid
    }

    fn table(&mut self, element: &MathElement, rows: &[&MathElement], style: &Style) -> MathBox {
        let cell_style = Style {
            display: false,
            ..style.clone()
        };
        let em = style.em();
        let mut cells: Vec<Vec<MathBox>> = Vec::new();
        for row in rows {
            let mut entries: Vec<&MathElement> = row.elements().collect();
            if row.name() == "mlabeledtr" && !entries.is_empty() {
                entries.remove(0);
            }
            let laid = match row.name() {
                "mtr" | "mlabeledtr" => entries
                    .iter()
                    .map(|cell| self.element(cell, &cell_style))
                    .collect(),
                _ => vec![self.element(row, &cell_style)],
            };
            cells.push(laid);
        }
        let columns = cells.iter().map(Vec::len).max().unwrap_or(0);
        let mut widths = vec![0.0_f32; columns];
        for row in &cells {
            for (width, cell) in widths.iter_mut().zip(row) {
                *width = width.max(cell.width);
            }
        }
        let column_gaps = list_lengths(
            element.attribute("columnspacing"),
            columns.saturating_sub(1),
            em * 0.8,
            |part| length(part, style),
        );
        let row_gaps = list_lengths(
            element.attribute("rowspacing"),
            cells.len().saturating_sub(1),
            em * X_HEIGHT * 1.2,
            |part| rise(part, style),
        );
        let aligns = list_words(element.attribute("columnalign"), columns);
        let heights: Vec<(f32, f32)> = cells
            .iter()
            .map(|row| {
                row.iter().fold((em * 0.75, em * 0.25), |(a, d), cell| {
                    (a.max(cell.ascent), d.max(cell.descent))
                })
            })
            .collect();
        // The rules at single sides of the table, half a gap outside its cells.
        let frame = element.attribute("frame").unwrap_or("none");
        let side = |name: &str, room: f32| {
            let drawn = frame.split_whitespace().any(|side| side == name);
            if drawn { room } else { 0.0 }
        };
        let (left, right) = (side("lhs", em * 0.4), side("rhs", em * 0.4));
        let row_room = em * X_HEIGHT * 0.6;
        let (above, below) = (side("above", row_room), side("below", row_room));
        let total_height = above
            + heights.iter().map(|(a, d)| a + d).sum::<f32>()
            + row_gaps.iter().sum::<f32>()
            + below;
        let width = left + widths.iter().sum::<f32>() + column_gaps.iter().sum::<f32>() + right;
        let axis = self.axis(style);
        let top = -axis - total_height / 2.0;
        let mut laid = MathBox {
            width,
            ascent: -top,
            descent: (total_height + top).max(0.0),
            ..MathBox::default()
        };
        let mut y = top + above;
        let stroke = ((em * 0.05).max(1.0), style.color);
        let row_lines = list_words(element.attribute("rowlines"), cells.len().saturating_sub(1));
        let column_lines = list_words(element.attribute("columnlines"), columns.saturating_sub(1));
        for (index, (row, (ascent, descent))) in cells.into_iter().zip(&heights).enumerate() {
            let baseline = y + ascent;
            let mut x = left;
            for (column, (cell, &column_width)) in row.into_iter().zip(&widths).enumerate() {
                let slack = column_width - cell.width;
                let offset = match aligns.get(column).map(String::as_str) {
                    Some("left") => 0.0,
                    Some("right") => slack,
                    _ => slack / 2.0,
                };
                laid.place(cell, vec2(x + offset, baseline));
                x += column_width + column_gaps.get(column).copied().unwrap_or(0.0);
            }
            y = baseline + descent;
            if let Some(gap) = row_gaps.get(index) {
                if let Some(line) = row_lines.get(index).filter(|line| *line != "none") {
                    let line_y = y + gap / 2.0;
                    laid.rule([pos2(0.0, line_y), pos2(width, line_y)], line, stroke);
                }
                y += gap;
            }
        }
        let bottom = top + total_height;
        let mut x = left;
        for (column, column_width) in widths.iter().take(columns.saturating_sub(1)).enumerate() {
            x += column_width;
            let gap = column_gaps.get(column).copied().unwrap_or(0.0);
            if let Some(line) = column_lines.get(column).filter(|line| *line != "none") {
                let line_x = x + gap / 2.0;
                laid.rule([pos2(line_x, top), pos2(line_x, bottom)], line, stroke);
            }
            x += gap;
        }
        for (room, from, to) in [
            (left, pos2(0.0, top), pos2(0.0, bottom)),
            (right, pos2(width, top), pos2(width, bottom)),
            (above, pos2(0.0, top), pos2(width, top)),
            (below, pos2(0.0, bottom), pos2(width, bottom)),
        ] {
            if room > 0.0 {
                laid.rule([from, to], "solid", stroke);
            }
        }
        if frame != "none" && left + right + above + below <= 0.0 {
            laid = framed(laid, em * 0.2, style.color);
        }
        laid
    }
}

/// Where an operator stands in its row, which sets its form: a minus first in a row is a sign.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Position {
    Alone,
    First,
    Middle,
    Last,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Variant {
    Upright,
    Italic,
    Bold,
    BoldItalic,
    Monospace,
}

fn variant(element: &MathElement, automatic: Variant) -> Variant {
    match element.attribute("mathvariant") {
        Some("italic") => Variant::Italic,
        Some("bold" | "bold-fraktur" | "bold-script" | "bold-sans-serif") => Variant::Bold,
        Some("bold-italic" | "sans-serif-bold-italic") => Variant::BoldItalic,
        Some("monospace") => Variant::Monospace,
        Some(_) => Variant::Upright,
        None => automatic,
    }
}

/// Single letters are italic, as in TeX: Latin and lower-case Greek; capital Greek stays upright.
fn auto_italic(c: char) -> bool {
    c.is_alphabetic() && !('\u{391}'..='\u{3a9}').contains(&c)
}

/// Whether two layouts of one text draw the same glyphs: the same places in egui's font texture.
fn same_glyphs(one: &Galley, other: &Galley) -> bool {
    fn glyphs(galley: &Galley) -> impl Iterator<Item = ([u16; 2], [u16; 2])> {
        let rows = galley.rows.iter().flat_map(|row| &row.row.glyphs);
        rows.map(|glyph| (glyph.uv_rect.min, glyph.uv_rect.max))
    }
    glyphs(one).eq(glyphs(other))
}

/// A script, Fraktur or double-struck letter or digit, or a Hebrew letter: its form carries the
/// meaning, and no other style of the plain letter looks like it.
fn ornate(c: char) -> bool {
    matches!(
        c,
        '\u{2102}' | '\u{210a}'..='\u{210d}' | '\u{2110}'..='\u{2112}' | '\u{2115}'
            | '\u{2118}'..='\u{211d}' | '\u{2124}' | '\u{2128}' | '\u{212c}' | '\u{212d}'
            | '\u{212f}'..='\u{2131}' | '\u{2133}'..='\u{2138}' | '\u{2145}'..='\u{2149}'
            | '\u{1d49c}'..='\u{1d59f}' | '\u{1d7d8}'..='\u{1d7e1}'
    )
}

/// A bold or bold italic Greek letter with serifs, which the text's fonts have in one weight.
fn bold_greek(c: char) -> bool {
    matches!(c, '\u{1d6a8}'..='\u{1d6e1}' | '\u{1d71c}'..='\u{1d755}' | '\u{1d7ca}' | '\u{1d7cb}')
}

/// A math alphanumeric symbol as the letter it styles, and its style: the theme's text fonts have
/// plain letters only.
fn plain_letter(c: char) -> (char, Option<Variant>) {
    let code = u32::from(c);
    let letterlike = match c {
        '\u{210e}' => Some(('h', Variant::Italic)),
        '\u{2102}' => Some(('C', Variant::Bold)),
        '\u{210d}' => Some(('H', Variant::Bold)),
        '\u{2115}' => Some(('N', Variant::Bold)),
        '\u{2119}' => Some(('P', Variant::Bold)),
        '\u{211a}' => Some(('Q', Variant::Bold)),
        '\u{211d}' => Some(('R', Variant::Bold)),
        '\u{2124}' => Some(('Z', Variant::Bold)),
        '\u{212c}' => Some(('B', Variant::Italic)),
        '\u{2130}' => Some(('E', Variant::Italic)),
        '\u{2131}' => Some(('F', Variant::Italic)),
        '\u{210b}' | '\u{210c}' => Some(('H', Variant::Italic)),
        '\u{2110}' | '\u{2111}' => Some(('I', Variant::Italic)),
        '\u{2112}' => Some(('L', Variant::Italic)),
        '\u{2133}' => Some(('M', Variant::Italic)),
        '\u{211b}' | '\u{211c}' => Some(('R', Variant::Italic)),
        '\u{212f}' => Some(('e', Variant::Italic)),
        '\u{210a}' => Some(('g', Variant::Italic)),
        '\u{2134}' => Some(('o', Variant::Italic)),
        // Fraktur; its H, I and R are above.
        '\u{212d}' => Some(('C', Variant::Italic)),
        '\u{2128}' => Some(('Z', Variant::Italic)),
        // Double-struck italic.
        '\u{2145}' => Some(('D', Variant::BoldItalic)),
        '\u{2146}' => Some(('d', Variant::BoldItalic)),
        '\u{2147}' => Some(('e', Variant::BoldItalic)),
        '\u{2148}' => Some(('i', Variant::BoldItalic)),
        '\u{2149}' => Some(('j', Variant::BoldItalic)),
        // `\hbar`: an h with a bar.
        '\u{210f}' => Some(('\u{127}', Variant::Italic)),
        '\u{1d6a4}' => Some(('\u{131}', Variant::Italic)),
        '\u{1d6a5}' => Some(('\u{237}', Variant::Italic)),
        _ => None,
    };
    if let Some((letter, variant)) = letterlike {
        return (letter, Some(variant));
    }
    // Mathematical Alphanumeric Symbols: thirteen alphabets of 52 letters, then digits.
    if (0x1d400..0x1d6a4).contains(&code) {
        let offset = code - 0x1d400;
        let alphabet = offset / 52;
        let index = offset % 52;
        let letter = if index < 26 {
            char::from_u32(u32::from(b'A') + index)
        } else {
            char::from_u32(u32::from(b'a') + index - 26)
        };
        let variant = match alphabet {
            0 | 4 | 6 | 7 | 9 => Variant::Bold,
            1 | 3 | 5 | 10 => Variant::Italic,
            2 | 11 => Variant::BoldItalic,
            12 => Variant::Monospace,
            _ => Variant::Upright,
        };
        return (letter.unwrap_or(c), Some(variant));
    }
    // Then five Greek alphabets of 58: capitals, nabla, small letters, the partial sign and six
    // letter variants.
    if (0x1d6a8..0x1d7ca).contains(&code) {
        let offset = code - 0x1d6a8;
        let letter = match offset % 58 {
            17 => Some('\u{3f4}'),
            25 => Some('\u{2207}'),
            51 => Some('\u{2202}'),
            index @ 0..=50 => char::from_u32(0x391 + index + if index > 25 { 6 } else { 0 }),
            index => [
                '\u{3f5}', '\u{3d1}', '\u{3f0}', '\u{3d5}', '\u{3f1}', '\u{3d6}',
            ]
            .get(index as usize - 52)
            .copied(),
        };
        let variant = match offset / 58 {
            0 | 3 => Variant::Bold,
            1 => Variant::Italic,
            _ => Variant::BoldItalic,
        };
        return (letter.unwrap_or(c), Some(variant));
    }
    if (0x1d7ce..=0x1d7ff).contains(&code) {
        let offset = code - 0x1d7ce;
        let digit = char::from_u32(u32::from(b'0') + offset % 10).unwrap_or(c);
        let variant = match offset / 10 {
            0 | 1 | 3 => Variant::Bold,
            4 => Variant::Monospace,
            _ => Variant::Upright,
        };
        return (digit, Some(variant));
    }
    (c, None)
}

/// A variant of a Greek letter as the letter itself: the fonts lack the variants.
fn common_form(c: char) -> char {
    match c {
        '\u{3f4}' => '\u{398}',
        '\u{3f5}' => '\u{3b5}',
        '\u{3d1}' => '\u{3b8}',
        '\u{3f0}' => '\u{3ba}',
        '\u{3d5}' => '\u{3c6}',
        '\u{3f1}' => '\u{3c1}',
        '\u{3d6}' => '\u{3c0}',
        c => c,
    }
}

/// A token's text as MathML reads it: leading and trailing spaces dropped and runs of space
/// collapsed; no-break spaces stay.
fn token_text(element: &MathElement) -> String {
    let text = element.text();
    text.split([' ', '\t', '\n', '\r'])
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

/// The baseline and the top and bottom of a galley's ink.
fn ink(galley: &Galley) -> (f32, f32, f32) {
    let mut baseline = None;
    let mut top = f32::INFINITY;
    let mut bottom = f32::NEG_INFINITY;
    for placed in &galley.rows {
        for glyph in &placed.row.glyphs {
            let line = placed.pos.y + glyph.pos.y;
            baseline.get_or_insert(line);
            if glyph.uv_rect.size.y > 0.0 {
                let ink_top = line + glyph.uv_rect.offset.y;
                top = top.min(ink_top);
                bottom = bottom.max(ink_top + glyph.uv_rect.size.y);
            }
        }
    }
    let baseline = baseline.unwrap_or(galley.size().y * 0.8);
    if top.is_finite() {
        (baseline, top, bottom)
    } else {
        (baseline, baseline, baseline)
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum OperatorKind {
    Relation,
    Binary,
    Large,
    Punctuation,
    Fence,
    Other,
}

/// What the operator dictionary says of an operator, as far as laying it out needs.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Operator {
    kind: OperatorKind,
    large: bool,
    movable_limits: bool,
    /// The space laid before it, in points.
    left: f32,
}

impl Operator {
    fn of(text: &str, element: &MathElement) -> Self {
        const RELATIONS: &str = "=<>:\u{2264}\u{2265}\u{2260}\u{2248}\u{2261}\u{223c}\u{2243}\u{2245}\u{221d}\u{2192}\u{2190}\u{2194}\u{21d2}\u{21d0}\u{21d4}\u{27f9}\u{27f8}\u{27fa}\u{27f6}\u{27f5}\u{21a6}\u{2208}\u{2209}\u{220b}\u{2282}\u{2283}\u{2286}\u{2287}\u{226a}\u{226b}\u{2223}\u{2225}\u{22a5}\u{2254}\u{227a}\u{227b}\u{2aaf}\u{2ab0}\u{2192}\u{21a4}\u{2191}\u{2193}";
        const BINARY: &str = "+\u{2212}\u{b1}\u{2213}\u{d7}\u{f7}\u{22c5}\u{2218}\u{2217}\u{2219}\u{222a}\u{2229}\u{2227}\u{2228}\u{2295}\u{2297}\u{2296}\u{2299}\u{2216}*";
        const LARGE: &str =
            "\u{2211}\u{220f}\u{2210}\u{22c3}\u{22c2}\u{22c0}\u{22c1}\u{2a01}\u{2a02}\u{2a00}";
        const PUNCTUATION: &str = ",;";
        let single = {
            let mut chars = text.chars();
            match (chars.next(), chars.next()) {
                (Some(c), None) => Some(c),
                _ => None,
            }
        };
        let is = |set: &str| single.is_some_and(|c| set.contains(c));
        let kind = if is(RELATIONS) {
            OperatorKind::Relation
        } else if is(BINARY) {
            OperatorKind::Binary
        } else if is(LARGE) || is_integral(text) {
            OperatorKind::Large
        } else if is(PUNCTUATION) {
            OperatorKind::Punctuation
        } else if Fence::of(text).is_some() {
            OperatorKind::Fence
        } else {
            OperatorKind::Other
        };
        let large = element
            .attribute("largeop")
            .map_or(kind == OperatorKind::Large, |value| value == "true");
        let movable_limits = element
            .attribute("movablelimits")
            .map_or(is(LARGE), |value| value == "true");
        Self {
            kind,
            large,
            movable_limits,
            left: 0.0,
        }
    }

    /// TeX's spaces either side, in ems.
    fn spacing(self) -> (f32, f32) {
        match self.kind {
            OperatorKind::Relation => (5.0 / 18.0, 5.0 / 18.0),
            OperatorKind::Binary => (4.0 / 18.0, 4.0 / 18.0),
            OperatorKind::Large => (1.0 / 18.0, 3.0 / 18.0),
            OperatorKind::Punctuation => (0.0, 3.0 / 18.0),
            OperatorKind::Fence | OperatorKind::Other => (0.0, 0.0),
        }
    }
}

fn is_integral(text: &str) -> bool {
    matches!(text, "\u{222b}" | "\u{222c}" | "\u{222d}" | "\u{222e}")
}

/// Whether an `mo` stretches to its row: a fence unless it says `stretchy="false"`.
fn stretches_vertically(element: &MathElement) -> bool {
    element.attribute("stretchy").map_or_else(
        || Fence::of(&token_text(element)).is_some(),
        |value| value == "true",
    ) && Fence::of(&token_text(element)).is_some()
}

/// The `mo` an element embellishes: itself, or its first child's for scripts and rows of one.
fn embellished_operator(element: &MathElement) -> Option<&MathElement> {
    match element.name() {
        "mo" => Some(element),
        "msub" | "msup" | "msubsup" | "munder" | "mover" | "munderover" | "mrow" | "mstyle" => {
            let mut children = element.elements();
            let first = children.next()?;
            if element.name() == "mrow" && children.next().is_some() {
                return None;
            }
            embellished_operator(first)
        }
        _ => None,
    }
}

/// An accent: a script of one accent character, which sits close over its base at full size.
fn is_accent(element: &MathElement) -> bool {
    matches!(element.name(), "mo" | "mi")
        && matches!(
            token_text(element).as_str(),
            "^" | "\u{2c6}"
                | "~"
                | "\u{2dc}"
                | "\u{a8}"
                | "\u{2d9}"
                | "\u{b4}"
                | "`"
                | "\u{2c7}"
                | "\u{2d8}"
                | "\u{2192}"
                | "\u{20d7}"
                | "\u{203e}"
                | "\u{af}"
                | "\u{2c9}"
                | "\u{302}"
                | "\u{303}"
                | "\u{307}"
                | "\u{308}"
        )
}

/// The fences drawn as strokes when they stretch.
#[derive(Clone, Copy)]
enum Fence {
    Paren(bool),
    Bracket(bool),
    Brace(bool),
    Angle(bool),
    Floor(bool),
    Ceil(bool),
    Bar,
    DoubleBar,
}

impl Fence {
    fn of(text: &str) -> Option<Self> {
        Some(match text {
            "(" => Self::Paren(true),
            ")" => Self::Paren(false),
            "[" => Self::Bracket(true),
            "]" => Self::Bracket(false),
            "{" => Self::Brace(true),
            "}" => Self::Brace(false),
            "\u{27e8}" | "\u{2329}" => Self::Angle(true),
            "\u{27e9}" | "\u{232a}" => Self::Angle(false),
            "\u{230a}" => Self::Floor(true),
            "\u{230b}" => Self::Floor(false),
            "\u{2308}" => Self::Ceil(true),
            "\u{2309}" => Self::Ceil(false),
            "|" | "\u{2223}" => Self::Bar,
            "\u{2016}" | "\u{2225}" => Self::DoubleBar,
            _ => return None,
        })
    }

    /// The fence's strokes in a box `width` wide from `top` to `bottom`.
    fn strokes(self, width: f32, top: f32, bottom: f32) -> Vec<Vec<Pos2>> {
        let height = bottom - top;
        let middle = f32::midpoint(top, bottom);
        let (open, left) = match self {
            Self::Paren(open)
            | Self::Bracket(open)
            | Self::Brace(open)
            | Self::Angle(open)
            | Self::Floor(open)
            | Self::Ceil(open) => (open, true),
            Self::Bar | Self::DoubleBar => (true, false),
        };
        let strokes = match self {
            Self::Paren(_) => vec![bezier(
                [
                    pos2(width * 0.85, top),
                    pos2(width * 0.1, top + height * 0.2),
                    pos2(width * 0.1, bottom - height * 0.2),
                    pos2(width * 0.85, bottom),
                ],
                24,
            )],
            Self::Bracket(_) => vec![vec![
                pos2(width * 0.8, top),
                pos2(width * 0.3, top),
                pos2(width * 0.3, bottom),
                pos2(width * 0.8, bottom),
            ]],
            Self::Floor(_) => vec![vec![
                pos2(width * 0.3, top),
                pos2(width * 0.3, bottom),
                pos2(width * 0.8, bottom),
            ]],
            Self::Ceil(_) => vec![vec![
                pos2(width * 0.8, top),
                pos2(width * 0.3, top),
                pos2(width * 0.3, bottom),
            ]],
            Self::Angle(_) => vec![vec![
                pos2(width * 0.8, top),
                pos2(width * 0.25, middle),
                pos2(width * 0.8, bottom),
            ]],
            Self::Brace(_) => {
                let mut points = bezier(
                    [
                        pos2(width * 0.9, top),
                        pos2(width * 0.45, top),
                        pos2(width * 0.55, middle - height * 0.05),
                        pos2(width * 0.15, middle),
                    ],
                    16,
                );
                points.extend(bezier(
                    [
                        pos2(width * 0.15, middle),
                        pos2(width * 0.55, middle + height * 0.05),
                        pos2(width * 0.45, bottom),
                        pos2(width * 0.9, bottom),
                    ],
                    16,
                ));
                vec![points]
            }
            Self::Bar => vec![vec![pos2(width / 2.0, top), pos2(width / 2.0, bottom)]],
            Self::DoubleBar => vec![
                vec![pos2(width * 0.35, top), pos2(width * 0.35, bottom)],
                vec![pos2(width * 0.65, top), pos2(width * 0.65, bottom)],
            ],
        };
        if left && !open {
            strokes
                .into_iter()
                .map(|stroke| stroke.into_iter().map(|p| pos2(width - p.x, p.y)).collect())
                .collect()
        } else {
            strokes
        }
    }
}

/// A brace lying across `width`, from `top` to `bottom`; `under` opens upwards.
fn brace_horizontal(width: f32, top: f32, bottom: f32, under: bool) -> Vec<Pos2> {
    let height = bottom - top;
    let (edge, tip) = if under { (top, bottom) } else { (bottom, top) };
    let middle = width / 2.0;
    let mut points = bezier(
        [
            pos2(0.0, edge),
            pos2(0.0, edge + (tip - edge) * 0.5),
            pos2(middle - height, edge + (tip - edge) * 0.45),
            pos2(middle, tip),
        ],
        12,
    );
    points.extend(bezier(
        [
            pos2(middle, tip),
            pos2(middle + height, edge + (tip - edge) * 0.45),
            pos2(width, edge + (tip - edge) * 0.5),
            pos2(width, edge),
        ],
        12,
    ));
    points
}

/// A cubic Bézier curve from `start` to `end`, sampled in `steps` segments.
fn bezier([start, first, second, end]: [Pos2; 4], steps: usize) -> Vec<Pos2> {
    (0..=steps)
        .map(|step| {
            let along = step as f32 / steps as f32;
            let rest = 1.0 - along;
            let point = start.to_vec2() * (rest * rest * rest)
                + first.to_vec2() * (3.0 * rest * rest * along)
                + second.to_vec2() * (3.0 * rest * along * along)
                + end.to_vec2() * (along * along * along);
            point.to_pos2()
        })
        .collect()
}

fn space(element: &MathElement, style: &Style) -> MathBox {
    let get = |name, read: fn(&str, &Style) -> Option<f32>| {
        element
            .attribute(name)
            .and_then(|value| read(value, style))
            .unwrap_or(0.0)
    };
    MathBox {
        width: get("width", length),
        ascent: get("height", rise).max(0.0),
        descent: get("depth", rise).max(0.0),
        ..MathBox::default()
    }
}

fn padded(element: &MathElement, mut laid: MathBox, style: &Style) -> MathBox {
    let read = |name, read: fn(&str, &Style) -> Option<f32>| {
        element.attribute(name).and_then(|value| read(value, style))
    };
    if let Some(voffset) = read("voffset", rise) {
        laid.shift(vec2(0.0, -voffset));
    }
    if let Some(lspace) = read("lspace", length) {
        laid.shift(vec2(lspace, 0.0));
    }
    if let Some(width) = read("width", length) {
        laid.width = width.max(0.0);
    }
    if let Some(ascent) = read("height", rise) {
        laid.ascent = ascent;
    }
    if let Some(depth) = read("depth", rise) {
        laid.descent = depth;
    }
    laid
}

fn enclose(element: &MathElement, laid: MathBox, style: &Style) -> MathBox {
    let em = style.em();
    let notation = element.attribute("notation").unwrap_or("longdiv");
    let line = ((em * 0.05).max(1.0), style.color);
    enclosed(laid, em * 0.2, line, notation)
}

/// `laid` with `pad` around it and the lines of `notation`, each `stroke` wide.
fn enclosed(laid: MathBox, pad: f32, (stroke, color): (f32, Color32), notation: &str) -> MathBox {
    let width = laid.width + pad * 2.0;
    let top = -(laid.ascent + pad);
    let bottom = laid.descent + pad;
    let mut out = MathBox {
        width,
        ascent: -top + stroke,
        descent: bottom + stroke,
        ..MathBox::default()
    };
    let corners = (
        pos2(0.0, top),
        pos2(width, top),
        pos2(width, bottom),
        pos2(0.0, bottom),
    );
    for word in notation.split_whitespace() {
        let (tl, tr, br, bl) = corners;
        let points = match word {
            "box" | "roundedbox" | "circle" => vec![tl, tr, br, bl, tl],
            "left" | "longdiv" => vec![tl, bl],
            "right" => vec![tr, br],
            "top" => vec![tl, tr],
            "bottom" => vec![bl, br],
            "updiagonalstrike" => vec![bl, tr],
            "downdiagonalstrike" => vec![tl, br],
            "verticalstrike" => vec![pos2(width / 2.0, top), pos2(width / 2.0, bottom)],
            "horizontalstrike" => {
                let y = f32::midpoint(top, bottom);
                vec![pos2(0.0, y), pos2(width, y)]
            }
            _ => continue,
        };
        out.line(points, stroke, color);
        if word == "longdiv" {
            out.line(vec![tl, tr], stroke, color);
        }
    }
    out.place(laid, vec2(pad, 0.0));
    out
}

/// The box with a frame drawn `pad` outside it.
fn framed(laid: MathBox, pad: f32, color: Color32) -> MathBox {
    enclosed(laid, pad, (1.0, color), "box")
}

/// The longest length, up and down and across, in ems, that a source sets: any number may stand
/// in it, and the text around the math makes room for it (RC-MATH-PREVIEW-1.6).
const MAX_HEIGHT: f32 = 10.0;
const MAX_WIDTH: f32 = 50.0;
/// The thickest fraction rule, in ems.
const MAX_RULE: f32 = 2.0;
/// How small and large `mathsize` makes math, all sizes around it taken together.
const MIN_SIZE_FACTOR: f32 = 0.1;
const MAX_SIZE_FACTOR: f32 = 5.0;

/// A length up or down.
fn rise(value: &str, style: &Style) -> Option<f32> {
    let most = MAX_HEIGHT * style.em();
    length(value, style).map(|length| length.clamp(-most, most))
}

/// A length across, in points: `em`, `ex`, `px`, `pt`, `mu`, a percentage of the em, a named math
/// space, or a bare number of ems.
fn length(value: &str, style: &Style) -> Option<f32> {
    let em = style.em();
    let value = value.trim();
    let named = match value {
        "veryverythinmathspace" => Some(1.0),
        "verythinmathspace" => Some(2.0),
        "thinmathspace" => Some(3.0),
        "mediummathspace" => Some(4.0),
        "thickmathspace" => Some(5.0),
        "verythickmathspace" => Some(6.0),
        "veryverythickmathspace" => Some(7.0),
        "negativeveryverythinmathspace" => Some(-1.0),
        "negativeverythinmathspace" => Some(-2.0),
        "negativethinmathspace" => Some(-3.0),
        "negativemediummathspace" => Some(-4.0),
        "negativethickmathspace" => Some(-5.0),
        "negativeverythickmathspace" => Some(-6.0),
        "negativeveryverythickmathspace" => Some(-7.0),
        _ => None,
    };
    if let Some(eighteenths) = named {
        return Some(em * eighteenths / 18.0);
    }
    let split = value
        .find(|c: char| !(c.is_ascii_digit() || matches!(c, '.' | '-' | '+')))
        .unwrap_or(value.len());
    let number: f32 = str_part(value, ..split).parse().ok()?;
    let points = match str_part(value, split..) {
        "em" | "" => number * em,
        "ex" => number * em * X_HEIGHT,
        "px" => number,
        "pt" => number * 4.0 / 3.0,
        "mu" => number * em / 18.0,
        "%" => number / 100.0 * em,
        _ => return None,
    };
    let most = MAX_WIDTH * em;
    points.is_finite().then(|| points.clamp(-most, most))
}

fn scale_factor(value: &str) -> Option<f32> {
    let value = value.trim();
    if let Some(percent) = value.strip_suffix('%') {
        let factor = percent.parse::<f32>().ok().map(|p| p / 100.0);
        return factor.filter(|f| f.is_finite() && *f > 0.0);
    }
    let factor = value.strip_suffix("em").and_then(|n| n.parse::<f32>().ok());
    factor.filter(|f| f.is_finite() && *f > 0.0)
}

fn script_level(value: &str, current: u8) -> u8 {
    let value = value.trim();
    let parse = |n: &str| n.parse::<u8>().ok();
    if let Some(up) = value.strip_prefix('+') {
        parse(up).map_or(current, |n| current.saturating_add(n))
    } else if let Some(down) = value.strip_prefix('-') {
        parse(down).map_or(current, |n| current.saturating_sub(n))
    } else {
        parse(value).unwrap_or(current)
    }
}

/// A list attribute's lengths, the last repeating: `count` of them.
fn list_lengths(
    value: Option<&str>,
    count: usize,
    default: f32,
    read: impl Fn(&str) -> Option<f32>,
) -> Vec<f32> {
    let given: Vec<f32> = value
        .map(|value| value.split_whitespace().filter_map(&read).collect())
        .unwrap_or_default();
    (0..count)
        .map(|index| {
            given
                .get(index)
                .or_else(|| given.last())
                .copied()
                .unwrap_or(default)
        })
        .collect()
}

/// A list attribute's words, the last repeating: `count` of them.
fn list_words(value: Option<&str>, count: usize) -> Vec<String> {
    let given: Vec<&str> = value
        .map(|v| v.split_whitespace().collect())
        .unwrap_or_default();
    (0..count)
        .filter_map(|index| {
            given
                .get(index)
                .or_else(|| given.last())
                .map(|w| (*w).to_owned())
        })
        .collect()
}

/// The CSS color words a formula knows.
const COLOR_WORDS: [&str; 25] = [
    "aqua", "black", "blue", "brown", "cyan", "fuchsia", "gold", "gray", "green", "grey", "indigo",
    "lime", "magenta", "maroon", "navy", "olive", "orange", "pink", "purple", "red", "silver",
    "teal", "violet", "white", "yellow",
];

/// A `mathcolor` or `mathbackground`: a hex value or a CSS color word.
fn parse_color(value: &str) -> Option<Color32> {
    let color = if let Some(digits) = value.strip_prefix('#') {
        Rgba::from_hex(digits)
    } else {
        let word = value.to_ascii_lowercase();
        let known = COLOR_WORDS.contains(&word.as_str());
        known.then(|| Rgba::named(&word)).flatten()
    };
    color.map(Rgba::color32)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn styled_letters_read_as_plain_letters() {
        assert_eq!(plain_letter('\u{1d431}'), ('x', Some(Variant::Bold)));
        assert_eq!(plain_letter('\u{1d44e}'), ('a', Some(Variant::Italic)));
        assert_eq!(plain_letter('\u{211d}'), ('R', Some(Variant::Bold)));
        assert_eq!(plain_letter('\u{1d7ce}'), ('0', Some(Variant::Bold)));
        assert_eq!(plain_letter('q'), ('q', None));
        // Fraktur C, and the double-struck and sans-serif alphabets.
        assert_eq!(plain_letter('\u{212d}'), ('C', Some(Variant::Italic)));
        assert_eq!(plain_letter('\u{1d53c}'), ('E', Some(Variant::Bold)));
        assert_eq!(plain_letter('\u{1d608}'), ('A', Some(Variant::Italic)));
        assert_eq!(plain_letter('\u{1d63c}'), ('A', Some(Variant::BoldItalic)));
        // The ends and the odd places of the Greek alphabets.
        for (styled, letter, variant) in [
            ('\u{1d6a8}', '\u{391}', Variant::Bold),
            ('\u{1d6b9}', '\u{398}', Variant::Bold),
            ('\u{1d6ba}', '\u{3a3}', Variant::Bold),
            ('\u{1d6c0}', '\u{3a9}', Variant::Bold),
            ('\u{1d6c1}', '\u{2207}', Variant::Bold),
            ('\u{1d6c2}', '\u{3b1}', Variant::Bold),
            ('\u{1d6da}', '\u{3c9}', Variant::Bold),
            ('\u{1d6db}', '\u{2202}', Variant::Bold),
            ('\u{1d6dc}', '\u{3b5}', Variant::Bold),
            ('\u{1d6e1}', '\u{3c0}', Variant::Bold),
            ('\u{1d6e4}', '\u{393}', Variant::Italic),
            ('\u{1d736}', '\u{3b1}', Variant::BoldItalic),
            ('\u{1d7c9}', '\u{3c0}', Variant::BoldItalic),
        ] {
            let (plain, style) = plain_letter(styled);
            assert_eq!(
                (common_form(plain), style),
                (letter, Some(variant)),
                "{styled}"
            );
        }
    }

    #[test]
    fn reads_colors_and_lists() {
        assert_eq!(parse_color("#f00"), Some(Color32::from_rgb(255, 0, 0)));
        assert_eq!(parse_color("Teal"), Some(Color32::from_rgb(0, 128, 128)));
        assert_eq!(parse_color("url"), None);
        assert_eq!(
            list_words(Some("right left"), 4),
            ["right", "left", "left", "left"]
        );
        assert_eq!(script_level("+2", 1), 3);
        assert_eq!(script_level("-3", 1), 0);
    }
}
