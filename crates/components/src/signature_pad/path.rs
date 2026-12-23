//! The geometry of drawn signatures: smoothed stroke paths and standalone SVG output
//! (after ui-components' `signature-path.ts`).

use egui::Pos2;

/// A signature drawn with a pointer: one SVG path per stroke, in a `width` by `height` space.
#[derive(Clone, Debug, PartialEq)]
pub struct DrawnSignature {
    /// The drawing space's width: the SVG `viewBox` width the paths are drawn in.
    pub width: f32,
    /// The drawing space's height.
    pub height: f32,
    /// SVG path data, one entry per stroke, in drawing order.
    pub paths: Vec<String>,
}

/// A signature given as an existing image: a `data:` URL with its media type and natural size.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ImageSignature {
    /// The image as a `data:` URL.
    pub src: String,
    /// The media type, such as `image/png`.
    pub mime: String,
    /// The natural width, in pixels.
    pub width: u32,
    /// The natural height, in pixels.
    pub height: u32,
}

/// A drawn, typed or image signature. A field with no signature holds `None`.
#[derive(Clone, Debug, PartialEq)]
pub enum SignatureValue {
    /// Drawn strokes.
    Drawn(DrawnSignature),
    /// The signer's name, typed: the keyboard alternative to drawing.
    Typed(String),
    /// An uploaded or pasted image.
    Image(ImageSignature),
}

impl SignatureValue {
    /// Whether the value signs nothing: blank text, no stroke or an empty image source.
    pub fn is_empty(&self) -> bool {
        match self {
            Self::Drawn(drawing) => drawing.paths.is_empty(),
            Self::Typed(text) => text.trim().is_empty(),
            Self::Image(image) => image.src.is_empty(),
        }
    }
}

/// The drawing space of a new signature: three times as wide as it is high.
pub const SIGNATURE_SPACE: (f32, f32) = (600.0, 200.0);

/// Points closer than this to the previous kept point add nothing a reader can see.
const MINIMUM_STEP: f32 = 1.5;

/// The pen width of a standalone signature, in drawing-space units.
const EXPORT_STROKE_WIDTH: u32 = 3;

/// The drawing without its last stroke, or `None` when that stroke was its only one.
pub fn without_last_stroke(drawing: &DrawnSignature) -> Option<DrawnSignature> {
    (drawing.paths.len() > 1).then(|| DrawnSignature {
        paths: drawing
            .paths
            .get(..drawing.paths.len() - 1)
            .unwrap_or_default()
            .to_vec(),
        ..drawing.clone()
    })
}

fn coordinate(value: f32) -> String {
    let rounded = (value * 10.0).round() / 10.0;
    if rounded == 0.0 {
        "0".to_owned()
    } else {
        format!("{rounded}")
    }
}

fn point(at: Pos2) -> String {
    format!("{} {}", coordinate(at.x), coordinate(at.y))
}

fn curve_to_midpoint(control: Pos2, next: Pos2) -> String {
    format!(" Q{} {}", point(control), point(control.lerp(next, 0.5)))
}

/// One live stroke built as pointer positions arrive: quadratic curves through the midpoints of
/// the kept positions, then a line to the last one (RC-SIGNATURE-PAD-2.2).
#[derive(Clone, Debug, PartialEq)]
pub struct SignatureStroke {
    prefix: String,
    first: Pos2,
    control: Option<Pos2>,
    last: Option<Pos2>,
    path: String,
}

impl SignatureStroke {
    /// A stroke starting at `first`: a dot until it moves.
    pub fn new(first: Pos2) -> Self {
        let prefix = format!("M{}", point(first));
        let path = format!("{prefix} L{}", point(first));
        Self {
            prefix,
            first,
            control: None,
            last: None,
            path,
        }
    }

    /// Adds a position; only the trailing curve and the endpoint change.
    pub fn add(&mut self, at: Pos2) {
        let from = self.last.unwrap_or(self.first);
        if from.distance(at) >= MINIMUM_STEP {
            if let (Some(control), Some(last)) = (self.control, self.last) {
                self.prefix += &curve_to_midpoint(control, last);
            }
            self.control = self.last;
            self.last = Some(at);
        }
        let tail = self
            .control
            .map(|control| curve_to_midpoint(control, at))
            .unwrap_or_default();
        self.path = format!("{}{tail} L{}", self.prefix, point(at));
    }

    /// The stroke's path data.
    pub fn path(&self) -> &str {
        &self.path
    }
}

fn escape_attribute(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('"', "&quot;")
        .replace('<', "&lt;")
}

/// A drawn signature as standalone SVG markup: round, unfilled strokes in `currentColor`
/// (RC-SIGNATURE-PAD-1.5).
pub fn format_signature_svg(drawing: &DrawnSignature) -> String {
    let (width, height) = (drawing.width, drawing.height);
    let mut paths = String::new();
    for path in &drawing.paths {
        crate::common::append(
            &mut paths,
            format_args!("<path d=\"{}\"/>", escape_attribute(path)),
        );
    }
    format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 {width} {height}\" \
         width=\"{width}\" height=\"{height}\" fill=\"none\" stroke=\"currentColor\" \
         stroke-width=\"{EXPORT_STROKE_WIDTH}\" stroke-linecap=\"round\" \
         stroke-linejoin=\"round\">{paths}</svg>"
    )
}

/// A drawn signature as a `data:` URL of its SVG markup.
pub fn format_signature_data_url(drawing: &DrawnSignature) -> String {
    let markup = format_signature_svg(drawing);
    let mut url = String::from("data:image/svg+xml,");
    for byte in markup.bytes() {
        // `encodeURIComponent` keeps these as they are.
        if byte.is_ascii_alphanumeric() || b"-_.!~*'()".contains(&byte) {
            url.push(char::from(byte));
        } else {
            crate::common::append(&mut url, format_args!("%{byte:02X}"));
        }
    }
    url
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::pos2;

    #[test]
    fn smooths_through_midpoints() {
        let mut stroke = SignatureStroke::new(pos2(0.0, 0.0));
        stroke.add(pos2(10.0, 0.0));
        stroke.add(pos2(20.0, 10.0));
        stroke.add(pos2(30.0, 10.0));
        assert_eq!(stroke.path(), "M0 0 Q10 0 15 5 Q20 10 25 10 L30 10");
    }

    #[test]
    fn drops_close_points_but_keeps_the_end() {
        let mut stroke = SignatureStroke::new(pos2(0.0, 0.0));
        stroke.add(pos2(0.5, 0.5));
        assert_eq!(stroke.path(), "M0 0 L0.5 0.5");
        let dot = SignatureStroke::new(pos2(4.0, 4.0));
        assert_eq!(dot.path(), "M4 4 L4 4");
    }

    #[test]
    fn writes_escaped_svg() {
        let drawing = DrawnSignature {
            width: 600.0,
            height: 200.0,
            paths: vec!["M0 0 L1 1\"".to_owned()],
        };
        let svg = format_signature_svg(&drawing);
        assert!(svg.contains("viewBox=\"0 0 600 200\""));
        assert!(svg.contains("d=\"M0 0 L1 1&quot;\""));
        assert!(format_signature_data_url(&drawing).starts_with("data:image/svg+xml,%3Csvg"));
    }
}
