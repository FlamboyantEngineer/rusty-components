//! MathML markup through an allow-list (RC-MATH-PREVIEW-1.4, 3.1, 3.2): a forgiving parser for
//! the markup a renderer answers, the MathML Core elements and presentation attributes that
//! survive it, and the standalone markup that copies as an equation.

/// The MathML Core presentation elements kept; any other element is dropped with its content.
const ELEMENTS: &[&str] = &[
    "math",
    "semantics",
    "annotation",
    "mrow",
    "mi",
    "mn",
    "mo",
    "ms",
    "mtext",
    "mspace",
    "msub",
    "msup",
    "msubsup",
    "munder",
    "mover",
    "munderover",
    "mmultiscripts",
    "mprescripts",
    "none",
    "mfrac",
    "msqrt",
    "mroot",
    "mstyle",
    "mpadded",
    "mphantom",
    "menclose",
    "merror",
    "mtable",
    "mtr",
    "mtd",
    "mlabeledtr",
];

/// The presentation attributes kept; any other, `href`, `style`, `class` and event handlers
/// included, is dropped.
const ATTRIBUTES: &[&str] = &[
    "accent",
    "accentunder",
    "columnalign",
    "columnlines",
    "columnspacing",
    "columnspan",
    "depth",
    "display",
    "displaystyle",
    "encoding",
    "fence",
    "form",
    "frame",
    "height",
    "largeop",
    "linethickness",
    "lspace",
    "mathbackground",
    "mathcolor",
    "mathsize",
    "mathvariant",
    "maxsize",
    "minsize",
    "movablelimits",
    "notation",
    "rowalign",
    "rowlines",
    "rowspacing",
    "rowspan",
    "rspace",
    "scriptlevel",
    "separator",
    "stretchy",
    "symmetric",
    "voffset",
    "width",
];

/// HTML elements whose content is raw text: it is skipped whole, so a `<` inside it opens no tag.
const RAW_TEXT: &[&str] = &[
    "script", "style", "textarea", "title", "xmp", "iframe", "noembed", "noframes", "noscript",
];

/// HTML elements that never have content.
const VOID: &[&str] = &[
    "area", "base", "br", "col", "embed", "hr", "img", "input", "link", "meta", "source", "track",
    "wbr",
];

/// The deepest markup read, far beyond any real formula: the tree is walked, laid out and dropped
/// recursively, so deeper markup would overflow the stack.
const MAX_DEPTH: usize = 128;

/// A node of sanitized math: an element or its text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MathNode {
    /// A kept MathML element.
    Element(MathElement),
    /// Text, its character references decoded.
    Text(String),
}

/// A MathML element that passed the allow-list (RC-MATH-PREVIEW-1.4): a MathML Core element with
/// its presentation attributes, holding only such elements and text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MathElement {
    name: String,
    attributes: Vec<(String, String)>,
    children: Vec<MathNode>,
}

impl MathElement {
    /// The element's local name, lower case: `math`, `mrow`, `mi`, ….
    pub fn name(&self) -> &str {
        &self.name
    }

    /// An attribute's value, by its lower-case name.
    pub fn attribute(&self, name: &str) -> Option<&str> {
        self.attributes
            .iter()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.as_str())
    }

    /// The kept attributes, in their order in the markup.
    pub fn attributes(&self) -> impl Iterator<Item = (&str, &str)> {
        self.attributes
            .iter()
            .map(|(key, value)| (key.as_str(), value.as_str()))
    }

    /// The element's children, elements and text.
    pub fn children(&self) -> &[MathNode] {
        &self.children
    }

    /// The child elements, without the text between them.
    pub fn elements(&self) -> impl Iterator<Item = &MathElement> {
        self.children.iter().filter_map(|node| match node {
            MathNode::Element(element) => Some(element),
            MathNode::Text(_) => None,
        })
    }

    /// All the text the element holds, in order.
    pub fn text(&self) -> String {
        let mut text = String::new();
        self.push_text(&mut text);
        text
    }

    fn push_text(&self, out: &mut String) {
        for child in &self.children {
            match child {
                MathNode::Text(text) => out.push_str(text),
                MathNode::Element(element) => element.push_text(out),
            }
        }
    }
}

/// A parsed element, before the allow-list.
struct Raw {
    name: String,
    attributes: Vec<(String, String)>,
    children: Vec<RawNode>,
}

enum RawNode {
    Element(Raw),
    Text(String),
}

/// The first `<math>` element of `markup`, read as forgivingly as an HTML parser reads it and
/// rebuilt through the allow-list (RC-MATH-PREVIEW-3.1): MathML Core elements with their
/// presentation attributes and text; any other element is dropped with its content, and
/// `mathcolor` and `mathbackground` keep a color word or hex value only. The first in document
/// order is never nested in another, so math inside math draws once, inside its parent. `None`
/// when the markup holds no math, or nests elements more than 128 deep.
pub fn sanitize_math_markup(markup: &str) -> Option<MathElement> {
    let root = parse(markup)?;
    let math = first_math(&root.children)?;
    match keep(math) {
        Some(MathNode::Element(element)) => Some(element),
        _ => None,
    }
}

fn first_math(nodes: &[RawNode]) -> Option<&Raw> {
    nodes.iter().find_map(|node| match node {
        RawNode::Element(element) if element.name == "math" => Some(element),
        RawNode::Element(element) => first_math(&element.children),
        RawNode::Text(_) => None,
    })
}

fn keep(raw: &Raw) -> Option<MathNode> {
    if !ELEMENTS.contains(&raw.name.as_str()) {
        return None;
    }
    let attributes = raw
        .attributes
        .iter()
        .filter(|(name, value)| {
            ATTRIBUTES.contains(&name.as_str())
                && (!matches!(name.as_str(), "mathcolor" | "mathbackground") || is_color(value))
        })
        .cloned()
        .collect();
    let children = raw
        .children
        .iter()
        .filter_map(|child| match child {
            RawNode::Text(text) => Some(MathNode::Text(text.clone())),
            RawNode::Element(element) => keep(element),
        })
        .collect();
    Some(MathNode::Element(MathElement {
        name: raw.name.clone(),
        attributes,
        children,
    }))
}

/// A color word or a hex value, never a function such as `url()`.
fn is_color(value: &str) -> bool {
    match value.strip_prefix('#') {
        Some(hex) => (3..=8).contains(&hex.len()) && hex.bytes().all(|b| b.is_ascii_hexdigit()),
        None => !value.is_empty() && value.bytes().all(|b| b.is_ascii_alphabetic()),
    }
}

/// Reads markup into a tree the way an HTML parser forgives it: unclosed elements close at their
/// parent's end, stray end tags are ignored, comments and declarations are skipped, and raw-text
/// elements swallow their content. `None` when elements nest past [`MAX_DEPTH`].
fn parse(markup: &str) -> Option<Raw> {
    let mut stack = vec![Raw {
        name: String::new(),
        attributes: Vec::new(),
        children: Vec::new(),
    }];
    let mut rest = markup;
    while !rest.is_empty() {
        let Some(open) = rest.find('<') else {
            push_text(&mut stack, rest);
            break;
        };
        push_text(&mut stack, rest.get(..open).unwrap_or_default());
        rest = rest.get(open..).unwrap_or_default();
        if let Some(after) = rest.strip_prefix("<!--") {
            rest = after
                .find("-->")
                .map_or("", |end| after.get(end + 3..).unwrap_or_default());
        } else if rest.starts_with("<!") || rest.starts_with("<?") {
            rest = rest
                .find('>')
                .map_or("", |end| rest.get(end + 1..).unwrap_or_default());
        } else if let Some(after) = rest.strip_prefix("</") {
            let end = after.find('>').unwrap_or(after.len());
            let name = after
                .get(..end)
                .unwrap_or_default()
                .trim()
                .to_ascii_lowercase();
            rest = after.get(end + 1..).unwrap_or("");
            close(&mut stack, &name);
        } else if rest
            .get(1..)
            .unwrap_or_default()
            .starts_with(|c: char| c.is_ascii_alphabetic())
        {
            let (tag, after) = read_tag(rest.get(1..).unwrap_or_default());
            rest = after;
            if RAW_TEXT.contains(&tag.name.as_str()) {
                let closing = format!("</{}", tag.name);
                let lower = rest.to_ascii_lowercase();
                rest = lower.find(&closing).map_or("", |at| {
                    let after = rest.get(at..).unwrap_or_default();
                    after
                        .find('>')
                        .map_or("", |end| after.get(end + 1..).unwrap_or_default())
                });
                continue;
            }
            let element = Raw {
                name: tag.name,
                attributes: tag.attributes,
                children: Vec::new(),
            };
            if tag.closed || VOID.contains(&element.name.as_str()) {
                push_child(&mut stack, RawNode::Element(element));
            } else {
                if stack.len() > MAX_DEPTH {
                    return None;
                }
                stack.push(element);
            }
        } else {
            push_text(&mut stack, "<");
            rest = rest.get(1..).unwrap_or_default();
        }
    }
    while stack.len() > 1 {
        close_top(&mut stack);
    }
    stack.pop()
}

struct Tag {
    name: String,
    attributes: Vec<(String, String)>,
    closed: bool,
}

/// Reads a start tag after its `<`: its name, its attributes (quoted, bare or without a value,
/// with or without space between them) and whether it closes itself.
fn read_tag(text: &str) -> (Tag, &str) {
    let name_end = text
        .find(|c: char| c.is_whitespace() || c == '/' || c == '>')
        .unwrap_or(text.len());
    let mut tag = Tag {
        name: text
            .get(..name_end)
            .unwrap_or_default()
            .to_ascii_lowercase(),
        attributes: Vec::new(),
        closed: false,
    };
    let mut rest = text.get(name_end..).unwrap_or_default();
    loop {
        rest = rest.trim_start();
        if let Some(after) = rest.strip_prefix('>') {
            return (tag, after);
        }
        if let Some(after) = rest.strip_prefix("/>") {
            tag.closed = true;
            return (tag, after);
        }
        if let Some(after) = rest.strip_prefix('/') {
            rest = after;
            continue;
        }
        if rest.is_empty() {
            return (tag, rest);
        }
        let key_end = rest
            .find(|c: char| c.is_whitespace() || matches!(c, '=' | '>' | '/'))
            .unwrap_or(rest.len())
            .max(1);
        let key = rest.get(..key_end).unwrap_or_default().to_ascii_lowercase();
        rest = rest.get(key_end..).unwrap_or_default().trim_start();
        let mut value = String::new();
        if let Some(after) = rest.strip_prefix('=') {
            let after = after.trim_start();
            let (raw, remaining) = if let Some(quote @ ('"' | '\'')) = after.chars().next() {
                let body = after.get(1..).unwrap_or_default();
                let end = body.find(quote).unwrap_or(body.len());
                (
                    body.get(..end).unwrap_or_default(),
                    body.get(end + 1..).unwrap_or(""),
                )
            } else {
                let end = after
                    .find(|c: char| c.is_whitespace() || c == '>')
                    .unwrap_or(after.len());
                (
                    after.get(..end).unwrap_or_default(),
                    after.get(end..).unwrap_or_default(),
                )
            };
            value = decode(raw);
            rest = remaining;
        }
        if !tag.attributes.iter().any(|(name, _)| *name == key) {
            tag.attributes.push((key, value));
        }
    }
}

fn push_text(stack: &mut [Raw], text: &str) {
    if text.is_empty() {
        return;
    }
    let text = decode(text);
    if let Some(top) = stack.last_mut() {
        if let Some(RawNode::Text(last)) = top.children.last_mut() {
            last.push_str(&text);
        } else {
            top.children.push(RawNode::Text(text));
        }
    }
}

fn push_child(stack: &mut [Raw], node: RawNode) {
    if let Some(top) = stack.last_mut() {
        top.children.push(node);
    }
}

/// Closes the open element `name` and every element opened inside it; a stray end tag does
/// nothing.
fn close(stack: &mut Vec<Raw>, name: &str) {
    let Some(at) = stack.iter().skip(1).rposition(|open| open.name == name) else {
        return;
    };
    while stack.len() > at + 1 {
        close_top(stack);
    }
}

fn close_top(stack: &mut Vec<Raw>) {
    if let Some(done) = stack.pop() {
        push_child(stack, RawNode::Element(done));
    }
}

/// Decodes character references: numeric ones and the named ones math markup uses; an unknown
/// name stays as written.
fn decode(text: &str) -> String {
    if !text.contains('&') {
        return text.to_owned();
    }
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find('&') {
        out.push_str(rest.get(..at).unwrap_or_default());
        rest = rest.get(at..).unwrap_or_default();
        let end = rest.find(';').filter(|&end| end <= 32);
        let decoded = end.and_then(|end| reference(rest.get(1..end).unwrap_or_default()));
        if let (Some(end), Some(c)) = (end, decoded) {
            out.push(c);
            rest = rest.get(end + 1..).unwrap_or_default();
        } else {
            out.push('&');
            rest = rest.get(1..).unwrap_or_default();
        }
    }
    out.push_str(rest);
    out
}

fn reference(name: &str) -> Option<char> {
    if let Some(number) = name.strip_prefix('#') {
        let code = match number.strip_prefix(['x', 'X']) {
            Some(hex) => u32::from_str_radix(hex, 16).ok()?,
            None => number.parse().ok()?,
        };
        return char::from_u32(code).filter(|&c| c != '\0');
    }
    Some(match name {
        "amp" => '&',
        "lt" => '<',
        "gt" => '>',
        "quot" => '"',
        "apos" => '\'',
        "nbsp" => '\u{a0}',
        "minus" => '\u{2212}',
        "times" => '\u{d7}',
        "divide" => '\u{f7}',
        "plusmn" => '\u{b1}',
        "InvisibleTimes" => '\u{2062}',
        "ApplyFunction" => '\u{2061}',
        _ => return None,
    })
}

const MATHML_NAMESPACE: &str = "http://www.w3.org/1998/Math/MathML";
const TEX_ENCODING: &str = "application/x-tex";

/// The `<math>` element as standalone MathML markup in the MathML namespace (RC-MATH-PREVIEW-3.2),
/// its attributes and content kept; with `source`, when the math carries no TeX annotation, its
/// content is wrapped in `semantics` with the source as that annotation, so an editor that reads
/// LaTeX gets the source back.
pub fn math_markup(math: &MathElement, source: Option<&str>) -> String {
    let mut out = format!("<math xmlns=\"{MATHML_NAMESPACE}\"");
    for (name, value) in math.attributes() {
        if name != "xmlns" {
            crate::common::append(
                &mut out,
                format_args!(" {name}=\"{}\"", escape(value, true)),
            );
        }
    }
    out.push('>');
    match source.filter(|_| !has_tex_annotation(math)) {
        Some(source) => {
            out.push_str("<semantics><mrow>");
            write_children(&mut out, math.children());
            crate::common::append(
                &mut out,
                format_args!(
                    "</mrow><annotation encoding=\"{TEX_ENCODING}\">{}</annotation></semantics>",
                    escape(source, false)
                ),
            );
        }
        None => write_children(&mut out, math.children()),
    }
    out.push_str("</math>");
    out
}

fn has_tex_annotation(element: &MathElement) -> bool {
    element.elements().any(|child| {
        (child.name == "annotation" && child.attribute("encoding") == Some(TEX_ENCODING))
            || has_tex_annotation(child)
    })
}

fn write_children(out: &mut String, children: &[MathNode]) {
    for child in children {
        match child {
            MathNode::Text(text) => out.push_str(&escape(text, false)),
            MathNode::Element(element) => {
                out.push('<');
                out.push_str(&element.name);
                for (name, value) in element.attributes() {
                    crate::common::append(out, format_args!(" {name}=\"{}\"", escape(value, true)));
                }
                if element.children.is_empty() {
                    out.push_str("/>");
                } else {
                    out.push('>');
                    write_children(out, &element.children);
                    crate::common::append(out, format_args!("</{}>", element.name));
                }
            }
        }
    }
}

fn escape(text: &str, attribute: bool) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' if attribute => out.push_str("&quot;"),
            _ => out.push(c),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drops_what_the_allow_list_does_not_name() {
        let math = sanitize_math_markup(
            "<div><math display=\"block\" onclick=\"x()\"><mi href=\"u\" style=\"c\" \
             mathvariant=\"normal\">x</mi><script>if (a<b) {}</script><mtext>a &amp; b&nbsp;</mtext>\
             <mo mathcolor=\"url(x)\" mathbackground=\"#ff0\">+</mo><foreignObject><mi>y</mi>\
             </foreignObject></math><math><mi>z</mi></math></div>",
        )
        .expect("math");
        assert_eq!(math.attribute("display"), Some("block"));
        assert_eq!(math.attribute("onclick"), None);
        let names: Vec<&str> = math.elements().map(MathElement::name).collect();
        assert_eq!(names, ["mi", "mtext", "mo"]);
        let mi = math.elements().next().expect("mi");
        assert_eq!(
            mi.attributes().collect::<Vec<_>>(),
            [("mathvariant", "normal")]
        );
        assert_eq!(math.text(), "xa & b\u{a0}+");
        let mo = math.elements().nth(2).expect("mo");
        assert_eq!(mo.attribute("mathcolor"), None);
        assert_eq!(mo.attribute("mathbackground"), Some("#ff0"));
    }

    #[test]
    fn reads_attributes_run_together_and_unclosed_elements() {
        let math = sanitize_math_markup(
            "<math><mo stretchy=\"true\"minsize=\"1.2em\">|</mo><mrow><mi>a</mrow><mspace width=1em></math>",
        )
        .expect("math");
        let mo = math.elements().next().expect("mo");
        assert_eq!(mo.attribute("minsize"), Some("1.2em"));
        let names: Vec<&str> = math.elements().map(MathElement::name).collect();
        assert_eq!(names, ["mo", "mrow", "mspace"]);
        assert_eq!(sanitize_math_markup("<p>no math</p>"), None);
    }

    // RC-MATH-PREVIEW-3.1: markup nested past the limit is refused, not walked: this thread's
    // stack would not hold the walk.
    #[test]
    fn refuses_markup_nested_too_deep() {
        let nested = |depth: usize| {
            let (open, close) = ("<mrow>".repeat(depth), "</mrow>".repeat(depth));
            format!("<math>{open}<mi>x</mi>{close}</math>")
        };
        let kept = sanitize_math_markup(&nested(MAX_DEPTH - 2)).expect("within the limit");
        assert_eq!(kept.text(), "x");
        assert_eq!(sanitize_math_markup(&nested(MAX_DEPTH)), None);
        let refused = std::thread::Builder::new()
            .stack_size(256 * 1024)
            .spawn(move || sanitize_math_markup(&nested(100_000)).is_none())
            .expect("a thread")
            .join()
            .expect("no overflow");
        assert!(refused);
    }

    #[test]
    fn copies_as_standalone_markup_with_the_source() {
        let math =
            sanitize_math_markup("<math><mi>x</mi><mo>&lt;</mo><mn>1</mn></math>").expect("math");
        assert_eq!(
            math_markup(&math, Some("x<1")),
            "<math xmlns=\"http://www.w3.org/1998/Math/MathML\"><semantics><mrow><mi>x</mi>\
             <mo>&lt;</mo><mn>1</mn></mrow><annotation encoding=\"application/x-tex\">x&lt;1\
             </annotation></semantics></math>"
        );
        assert_eq!(
            math_markup(&math, None),
            "<math xmlns=\"http://www.w3.org/1998/Math/MathML\"><mi>x</mi><mo>&lt;</mo><mn>1</mn></math>"
        );
    }
}
