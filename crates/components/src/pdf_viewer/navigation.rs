//! The document's own navigation: its links, named destinations and outline, read from its
//! dictionaries with hayro-syntax when it opens (RC-PDF-VIEWER-2.4, 4.5, 10.3).

use std::collections::HashMap;

use egui::{Rect, pos2};
use hayro::hayro_interpret::util::TransformExt as _;
use hayro::hayro_syntax::Pdf;
use hayro::hayro_syntax::object::dict::keys;
use hayro::hayro_syntax::object::{Array, Dict, Name, Number, Object, ObjectIdentifier};
use hayro::kurbo::{Affine, Point};

/// Where a destination lands: a page and, when the destination names one, a spot on it in page
/// coordinates (points from the top-left corner of the page as displayed); a missing coordinate
/// keeps the view's own.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PdfDestination {
    /// The page, zero-based.
    pub page: usize,
    /// The spot's left edge, when the destination names it.
    pub left: Option<f32>,
    /// The spot's top edge, when the destination names it.
    pub top: Option<f32>,
}

/// What following a link or an outline entry does.
#[derive(Clone, Debug, PartialEq)]
pub enum PdfLinkTarget {
    /// Opens a web address, for the host to open (only `http`, `https` and `mailto`).
    Uri(String),
    /// Goes to a place in the document.
    Destination(PdfDestination),
    /// Goes to the next, previous, first or last page.
    Page(PageAction),
}

/// A named page action (`NextPage`, `PrevPage`, `FirstPage`, `LastPage`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PageAction {
    /// The next page.
    Next,
    /// The previous page.
    Previous,
    /// The first page.
    First,
    /// The last page.
    Last,
}

/// A link on a page: its area in page coordinates and where it goes.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct PageLink {
    pub rect: Rect,
    pub target: PdfLinkTarget,
}

/// One entry of the document's outline, with the entries nested under it.
#[derive(Clone, Debug, PartialEq)]
pub struct PdfOutlineItem {
    /// The entry's title.
    pub title: String,
    /// Where the entry goes; `None` for an entry that only groups others.
    pub target: Option<PdfLinkTarget>,
    /// The document opens the entry (a positive count).
    pub open: bool,
    /// The entries under it.
    pub children: Vec<PdfOutlineItem>,
}

/// What the document says about moving around it.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Navigation {
    /// Each page's links.
    pub links: Vec<Vec<PageLink>>,
    /// The named destinations, resolved.
    pub destinations: HashMap<String, PdfDestination>,
    pub outline: Vec<PdfOutlineItem>,
}

/// The most outline entries read, against a cycle or a runaway document.
const MAX_OUTLINE_ITEMS: usize = 10_000;

/// The most links read of the document, and of one page.
const MAX_LINKS: usize = 20_000;
const MAX_PAGE_LINKS: usize = 1_000;
/// The most annotations of any kind looked through for links in the document, and on one page.
const MAX_ANNOTATIONS: usize = 100_000;
const MAX_PAGE_ANNOTATIONS: usize = 5_000;

/// The most nodes and names read of the tree of named destinations, against a tree that lists its
/// branches again and again.
const MAX_NAME_TREE_ITEMS: usize = 200_000;
/// How deep a destination's dictionaries are followed: PDF has one, a cycle has no end.
const MAX_DESTINATION_DEPTH: usize = 4;

/// Decodes a PDF text string: UTF-16 with its byte-order mark, UTF-8 with its mark, else
/// `PDFDocEncoding`, read as Latin-1 (they share the printable characters that matter here).
pub(crate) fn text_string(bytes: &[u8]) -> String {
    if let Some(rest) = bytes.strip_prefix(&[0xfe, 0xff]) {
        let units: Vec<u16> = rest
            .as_chunks::<2>()
            .0
            .iter()
            .map(|pair| u16::from_be_bytes(*pair))
            .collect();
        return String::from_utf16_lossy(&units);
    }
    if let Some(rest) = bytes.strip_prefix(&[0xff, 0xfe]) {
        let units: Vec<u16> = rest
            .as_chunks::<2>()
            .0
            .iter()
            .map(|pair| u16::from_le_bytes(*pair))
            .collect();
        return String::from_utf16_lossy(&units);
    }
    if let Some(rest) = bytes.strip_prefix(&[0xef, 0xbb, 0xbf]) {
        return String::from_utf8_lossy(rest).into_owned();
    }
    bytes.iter().map(|byte| char::from(*byte)).collect()
}

/// Whether a web address is one the viewer offers to open: not `javascript:` or a file.
pub(crate) fn is_safe_uri(uri: &str) -> bool {
    let lower = uri.trim().to_ascii_lowercase();
    ["http://", "https://", "mailto:"]
        .iter()
        .any(|scheme| lower.starts_with(scheme))
}

struct Reader<'p> {
    pdf: &'p Pdf,
    /// Each page's object id, for destinations that name a page by reference.
    page_ids: HashMap<ObjectIdentifier, usize>,
    /// Each page's map from PDF user space to page coordinates.
    transforms: Vec<Affine>,
    named: HashMap<String, PdfDestination>,
}

impl<'p> Reader<'p> {
    fn new(pdf: &'p Pdf) -> Self {
        let pages = pdf.pages();
        let page_ids = pages
            .iter()
            .enumerate()
            .filter_map(|(index, page)| page.raw().obj_id().map(|id| (id, index)))
            .collect();
        let transforms = pages
            .iter()
            .map(|page| page.initial_transform(true).to_kurbo())
            .collect();
        Self {
            pdf,
            page_ids,
            transforms,
            named: HashMap::new(),
        }
    }

    fn catalog(&self) -> Option<Dict<'p>> {
        self.pdf.xref().get(self.pdf.xref().root_id())
    }

    /// An explicit destination: `[page /XYZ left top zoom]`, `[page /FitH top]`, and the like.
    fn explicit(&self, array: &Array<'_>) -> Option<PdfDestination> {
        let mut items = array.flex_iter();
        let page = match items.next::<Object<'_>>()? {
            Object::Dict(dict) => *self.page_ids.get(&dict.obj_id()?)?,
            Object::Number(number) => usize::try_from(number.as_i64()).ok()?,
            Object::Null(_)
            | Object::Boolean(_)
            | Object::String(_)
            | Object::Name(_)
            | Object::Array(_)
            | Object::Stream(_) => return None,
        };
        let transform = *self.transforms.get(page)?;
        let kind = items.next::<Name<'_>>();
        let mut number = || items.next::<Number>().map(|value| value.as_f64());
        let (x, y) = match kind.as_ref().map(Name::as_str) {
            Some("XYZ") => (number(), number()),
            Some("FitH" | "FitBH") => (None, number()),
            Some("FitV" | "FitBV") => (number(), None),
            Some("FitR") => {
                let left = number();
                let _bottom = number();
                let _right = number();
                (left, number())
            }
            _ => (None, None),
        };
        // A missing coordinate maps from 0 and is then dropped, so the other one still maps.
        let at = transform * Point::new(x.unwrap_or(0.0), y.unwrap_or(0.0));
        Some(PdfDestination {
            page,
            left: x.map(|_| at.x as f32),
            top: y.map(|_| at.y as f32),
        })
    }

    /// A destination given as an array, a name or a string, or a dictionary holding it in `D`.
    fn destination(&self, mut object: Object<'_>) -> Option<PdfDestination> {
        for _ in 0..=MAX_DESTINATION_DEPTH {
            object = match object {
                Object::Array(array) => return self.explicit(&array),
                Object::Name(name) => return self.named.get(name.as_str()).copied(),
                Object::String(name) => {
                    return self.named.get(&text_string(name.as_bytes())).copied();
                }
                Object::Dict(dict) => dict.get::<Object<'_>>(keys::D)?,
                Object::Null(_) | Object::Boolean(_) | Object::Number(_) | Object::Stream(_) => {
                    return None;
                }
            };
        }
        None
    }

    /// The named destinations of the catalog's `Dests` dictionary and its `Names` tree.
    fn read_named(&mut self) {
        let Some(catalog) = self.catalog() else {
            return;
        };
        let mut found = HashMap::new();
        if let Some(dests) = catalog.get::<Dict<'_>>(keys::DESTS) {
            for key in dests.keys() {
                if let Some(target) = dests
                    .get::<Object<'_>>(key.as_ref())
                    .and_then(|object| self.destination(object))
                {
                    found.insert(key.as_str().to_owned(), target);
                }
            }
        }
        if let Some(tree) = catalog
            .get::<Dict<'_>>(keys::NAMES)
            .and_then(|names| names.get::<Dict<'_>>(keys::DESTS))
        {
            let mut budget = MAX_NAME_TREE_ITEMS;
            self.read_name_tree(&tree, &mut found, &mut budget, 0);
        }
        self.named = found;
    }

    fn read_name_tree(
        &self,
        node: &Dict<'_>,
        found: &mut HashMap<String, PdfDestination>,
        budget: &mut usize,
        depth: usize,
    ) {
        if depth > 32 {
            return;
        }
        if let Some(names) = node.get::<Array<'_>>(keys::NAMES) {
            let mut items = names.flex_iter();
            while *budget > 0
                && let Some(key) = items.next::<hayro::hayro_syntax::object::String<'_>>()
            {
                *budget -= 1;
                let Some(value) = items.next::<Object<'_>>() else {
                    break;
                };
                if let Some(target) = self.destination(value) {
                    found.insert(text_string(key.as_bytes()), target);
                }
            }
        }
        if let Some(kids) = node.get::<Array<'_>>(keys::KIDS) {
            for kid in kids.iter::<Dict<'_>>() {
                if *budget == 0 {
                    return;
                }
                *budget -= 1;
                self.read_name_tree(&kid, found, budget, depth + 1);
            }
        }
    }

    /// What an action dictionary does: a web address, a destination or a page action.
    fn action(&self, action: &Dict<'_>) -> Option<PdfLinkTarget> {
        match action.get::<Name<'_>>(keys::S)?.as_str() {
            "URI" => {
                let uri = action.get::<hayro::hayro_syntax::object::String<'_>>(keys::URI)?;
                let uri = text_string(uri.as_bytes());
                is_safe_uri(&uri).then_some(PdfLinkTarget::Uri(uri))
            }
            "GoTo" => self
                .destination(action.get::<Object<'_>>(keys::D)?)
                .map(PdfLinkTarget::Destination),
            "Named" => {
                let page = match action.get::<Name<'_>>(keys::N)?.as_str() {
                    "NextPage" => PageAction::Next,
                    "PrevPage" => PageAction::Previous,
                    "FirstPage" => PageAction::First,
                    "LastPage" => PageAction::Last,
                    _ => return None,
                };
                Some(PdfLinkTarget::Page(page))
            }
            _ => None,
        }
    }

    /// Where a link annotation or an outline entry goes: its `Dest`, else its action `A`.
    fn target(&self, dict: &Dict<'_>) -> Option<PdfLinkTarget> {
        if let Some(dest) = dict.get::<Object<'_>>(keys::DEST) {
            return self.destination(dest).map(PdfLinkTarget::Destination);
        }
        self.action(&dict.get::<Dict<'_>>(keys::A)?)
    }

    /// A page's links, as many as `budget` still has annotations and links for.
    fn page_links(&self, index: usize, budget: &mut (usize, usize)) -> Vec<PageLink> {
        let Some(page) = self.pdf.pages().get(index) else {
            return Vec::new();
        };
        let Some(&transform) = self.transforms.get(index) else {
            return Vec::new();
        };
        let Some(annotations) = page.raw().get::<Array<'_>>(keys::ANNOTS) else {
            return Vec::new();
        };
        let (width, height) = page.render_dimensions();
        let shown = Rect::from_min_max(pos2(0.0, 0.0), pos2(width, height));
        let (looked, found) = budget;
        let room = MAX_PAGE_LINKS.min(*found);
        let links: Vec<PageLink> = annotations
            .iter::<Dict<'_>>()
            .take(MAX_PAGE_ANNOTATIONS.min(*looked))
            .inspect(|_| *looked -= 1)
            .filter(|annotation| {
                annotation
                    .get::<Name<'_>>(keys::SUBTYPE)
                    .is_some_and(|kind| kind.as_str() == "Link")
            })
            .filter_map(|annotation| {
                let [x0, y0, x1, y1] = annotation.get::<[f32; 4]>(keys::RECT)?;
                let a = transform * Point::new(f64::from(x0), f64::from(y0));
                let b = transform * Point::new(f64::from(x1), f64::from(y1));
                let rect =
                    Rect::from_two_pos(pos2(a.x as f32, a.y as f32), pos2(b.x as f32, b.y as f32));
                // Numbers that overflow make no place on the page.
                let rect = rect.is_finite().then(|| rect.intersect(shown))?;
                if !rect.is_positive() {
                    return None;
                }
                Some(PageLink {
                    rect,
                    target: self.target(&annotation)?,
                })
            })
            .take(room)
            .collect();
        *found -= links.len();
        links
    }

    fn outline(&self) -> Vec<PdfOutlineItem> {
        let Some(root) = self
            .catalog()
            .and_then(|catalog| catalog.get::<Dict<'_>>(keys::OUTLINES))
        else {
            return Vec::new();
        };
        let mut budget = MAX_OUTLINE_ITEMS;
        self.outline_level(root.get::<Dict<'_>>(keys::FIRST), &mut budget, 0)
    }

    fn outline_level(
        &self,
        first: Option<Dict<'_>>,
        budget: &mut usize,
        depth: usize,
    ) -> Vec<PdfOutlineItem> {
        let mut items = Vec::new();
        let mut next = first;
        while let Some(entry) = next {
            if *budget == 0 || depth > 32 {
                break;
            }
            *budget -= 1;
            let title = entry
                .get::<hayro::hayro_syntax::object::String<'_>>(keys::TITLE)
                .map(|title| text_string(title.as_bytes()))
                .unwrap_or_default();
            let count = entry.get::<i64>(keys::COUNT).unwrap_or(0);
            let children =
                self.outline_level(entry.get::<Dict<'_>>(keys::FIRST), budget, depth + 1);
            items.push(PdfOutlineItem {
                title,
                target: self.target(&entry),
                open: count > 0,
                children,
            });
            next = entry.get::<Dict<'_>>(keys::NEXT);
        }
        items
    }
}

/// Reads the document's links, named destinations and outline.
pub(crate) fn read_navigation(pdf: &Pdf) -> Navigation {
    let mut reader = Reader::new(pdf);
    reader.read_named();
    let mut budget = (MAX_ANNOTATIONS, MAX_LINKS);
    let links = (0..pdf.pages().len())
        .map(|index| reader.page_links(index, &mut budget))
        .collect();
    let outline = reader.outline();
    Navigation {
        links,
        outline,
        destinations: reader.named,
    }
}

#[cfg(test)]
mod tests {
    use super::{is_safe_uri, text_string};

    #[test]
    fn rc_pdf_viewer_2_4_text_strings_and_safe_addresses() {
        assert_eq!(text_string(b"Markets"), "Markets");
        assert_eq!(text_string(&[0xfe, 0xff, 0x00, 0x41, 0x00, 0xe9]), "Aé");
        assert!(is_safe_uri("https://example.com/"));
        assert!(is_safe_uri("mailto:someone@example.com"));
        assert!(!is_safe_uri("javascript:alert(1)"));
        assert!(!is_safe_uri("file:///etc/passwd"));
    }
}
