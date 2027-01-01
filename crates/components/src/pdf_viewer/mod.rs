//! PDF Viewer: reads a PDF drawn by hayro, page after page in a scrolling column, with zoom and
//! its fit modes, page navigation, a password prompt, the keys of a document reader, a text layer
//! to find and select text in, a context menu and the files the document carries
//! (RC-PDF-VIEWER-1 to 5, 8, 11, 12).

mod attachments;
mod engine;
mod find;
mod geometry;
mod limits;
mod links;
mod navigation;
mod reading;
mod release;
mod search;
mod sidebar;
mod text;
#[cfg(test)]
mod wakes;
mod zoom;

use std::collections::{BTreeSet, HashMap, HashSet};
use std::sync::{Arc, Mutex, PoisonError};

use egui::{
    Align, Context, Event, Frame, Id, Key, Layout, Margin, MouseWheelUnit, Rect, Response,
    ScrollArea, Sense, Stroke, StrokeKind, TextureHandle, TextureOptions, Ui, UiBuilder, Vec2,
    pos2, vec2,
};
use rusty_theme::{Size, Theme};

use crate::common::access::accesskit_node;
use crate::common::keys::take_exact;
use crate::common::part::slice_part;
use crate::common::{access::Describe as _, setters};
use crate::common::{focus_visible, overlay_frame, paint_focus_inset, rove};
use crate::feedback::{Banner, InlineError};
use crate::number_field::{Decimal, NumberField};
use crate::text_field::{TextField, TextFieldType};
use crate::theme::radius;
use crate::zoom_control::{ZoomControl, find_next_zoom_level, zoom_key};
use crate::{Button, Glyph, LabelLayout, LoadingRegion, MenuItem, Tone, Variant};

pub use attachments::{PdfAttachment, PdfAttachmentFile, PdfAttachmentKind};
use engine::{Answer, Done, Engine, OpenError, RenderKey};
use find::FindState;
pub use find::{PdfSearch, PdfSearchResult, PdfSearchStatus};
pub use geometry::PdfPosition;
use geometry::{Column, PADDING, Turns};
pub use links::{PdfDocument, PdfPageTextRead, PdfPageViewport, PdfRevealRect};
use navigation::Navigation;
pub use navigation::{PageAction, PdfDestination, PdfLinkTarget, PdfOutlineItem};
use reading::{OpenMenu, Selection};
pub use reading::{PdfMenuEntries, PdfMenuTarget, PdfPageSpot, PdfSelection};
pub use search::PdfSearchOptions;
use text::PageText;
pub use zoom::{PdfZoom, pdf_zoom_levels, resolve_zoom_levels, resolve_zoom_percent, zoom_scale};

/// The most device pixels one page bitmap holds, 2²⁵ (RC-PDF-VIEWER-2.1).
const MAX_PAGE_PIXELS: f32 = 33_554_432.0;
/// One wheel notch, in points, as a browser reports a mouse wheel (`deltaY: 100`).
const NOTCH: f32 = 100.0;
/// How far an arrow key scrolls the pages.
const ARROW_STEP: f32 = 40.0;

/// Strings of the provider's `content` and `common` sets (`src/core/locales/en.json`).
mod strings {
    pub const DOCUMENT: &str = "Document";
    pub const DOCUMENT_FAILED: &str = "The document could not be opened.";
    pub const PASSWORD: &str = "Password";
    pub const PASSWORD_REQUIRED: &str =
        "This document is protected. Enter its password to open it.";
    pub const PASSWORD_INCORRECT: &str = "The password is incorrect. Try again.";
    pub const OPEN_DOCUMENT: &str = "Open";
    pub const ZOOM_IN: &str = "Zoom in";
    pub const ZOOM_OUT: &str = "Zoom out";
    pub const FIT_WIDTH: &str = "Fit page width";
    pub const FIT_PAGE: &str = "Fit whole page";
    pub const PAGE: &str = "Page";
    pub const PREVIOUS_PAGE: &str = "Previous page";
    pub const NEXT_PAGE: &str = "Next page";
    pub const FIND_IN_DOCUMENT: &str = "Find in document";
    pub const HIGHLIGHT_ALL: &str = "Highlight all";
    pub const MATCH_CASE: &str = "Match case";
    pub const IGNORE_ACCENTS: &str = "Ignore accents";
    pub const WHOLE_WORDS: &str = "Whole words";
    pub const COPY: &str = "Copy";
    pub const SIDEBAR: &str = "Sidebar";
    pub const PAGES: &str = "Pages";
    pub const OUTLINE: &str = "Outline";
    pub const MORE_OPTIONS: &str = "More options";
    pub const ROTATE_CLOCKWISE: &str = "Rotate clockwise";
    pub const ROTATE_COUNTERCLOCKWISE: &str = "Rotate counterclockwise";
    pub const DOWNLOAD: &str = "Download";
    pub const ATTACHMENTS: &str = "Attachments";

    pub fn open_attachment(name: &str) -> String {
        format!("Open attachment {name}")
    }

    pub fn no_preview(name: &str) -> String {
        format!("{name} can't be shown here.")
    }

    pub fn back_to(name: &str) -> String {
        format!("Back to {name}")
    }

    pub fn download_file(name: &str) -> String {
        format!("Download {name}")
    }

    pub fn maps_missing(names: &str) -> String {
        format!(
            "Some text may not show or be found: the document uses character maps this application does not have ({names})."
        )
    }

    pub fn of_total(total: usize) -> String {
        format!("of {total}")
    }

    pub fn controls_for(name: &str) -> String {
        format!("{name} controls")
    }

    pub fn page_number(page_number: usize) -> String {
        format!("Page {page_number}")
    }

    pub fn page_failed(page_number: usize) -> String {
        format!("Page {page_number} could not be drawn.")
    }
}

/// Where the viewer's document stands.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum PdfStatus {
    /// No document yet, or it is opening (`data-loading`).
    #[default]
    Loading,
    /// The document waits for its password (`data-locked`).
    Locked,
    /// The document could not be opened (`data-error`), with the engine's reason.
    Failed(String),
    /// The document is open.
    Open,
}

/// What [`PdfViewer::show`] reports.
#[derive(Debug)]
pub struct PdfViewerResponse {
    /// The whole viewer.
    pub response: Response,
    /// Where the document stands.
    pub status: PdfStatus,
    /// The document's pages, 0 until it opens.
    pub page_count: usize,
    /// The page the reader is on, zero-based.
    pub current_page: usize,
    /// The page the reader moved to this frame (`onPageChange`).
    pub page_changed: Option<usize>,
    /// The zoom requested or newly applied this frame, with the percent it applies
    /// (`onZoomChange`, RC-PDF-VIEWER-3.1).
    pub zoom_changed: Option<(PdfZoom, f64)>,
    /// The zoom applied, in percent.
    pub zoom_percent: f64,
    /// The document failed to open this frame, with the reason (`onError`).
    pub error: Option<String>,
    /// A page failed to draw this frame (`onPageError`).
    pub page_error: Option<(usize, String)>,
    /// Where the top edge of the view moved to this frame (`onVisiblePositionChange`).
    pub visible_position: Option<PdfPosition>,
    /// Pages near the view are still being drawn.
    pub drawing: bool,
    /// The predefined character maps the pages drawn so far name and this build does not have, by
    /// name: their text is missing (RC-PDF-VIEWER-2.7).
    pub missing_character_maps: Arc<[String]>,
    /// The sidebar shows (RC-PDF-VIEWER-10.1).
    pub sidebar_open: bool,
    /// The reader's rotation of every page, clockwise degrees: 0, 90, 180 or 270
    /// (RC-PDF-VIEWER-9.2).
    pub rotation: u16,
    /// The rotation the reader chose this frame.
    pub rotation_changed: Option<u16>,
    /// The document to save, once, when the reader chose Download (RC-PDF-VIEWER-9.4).
    pub download: Option<PdfDownload>,
    /// The find: its query, options, status, count and current match (RC-PDF-VIEWER-5).
    pub search: PdfSearch,
    /// The query typed or cleared this frame (`onSearchQueryChange`, RC-PDF-VIEWER-5.4).
    pub query_changed: Option<String>,
    /// The find options chosen this frame (`onSearchOptionsChange`, RC-PDF-VIEWER-5.7).
    pub options_changed: Option<PdfSearchOptions>,
    /// The match the find moved to this frame (`onMatchIndexChange`, RC-PDF-VIEWER-5.5).
    pub match_changed: Option<usize>,
    /// The reader's selection, as last reported: set when the pointer or a key is released
    /// with text selected, `None` once it is gone (RC-PDF-VIEWER-11.3).
    pub selection: Option<PdfSelection>,
    /// [`Self::selection`] changed this frame (`onSelectionChange`).
    pub selection_changed: bool,
    /// A page was clicked this frame (`onPageClick`, RC-PDF-VIEWER-11.2).
    pub page_click: Option<PdfPageSpot>,
    /// A caller's context menu entry was chosen this frame, with what the menu was opened for
    /// (RC-PDF-VIEWER-8.3, 8.4).
    pub menu_action: Option<(String, PdfMenuTarget)>,
    /// A link was followed this frame, with where it went (RC-PDF-VIEWER-2.4).
    pub link_followed: Option<PdfLinkTarget>,
    /// The document's outline, empty without one (RC-PDF-VIEWER-10.3).
    pub outline: Arc<[PdfOutlineItem]>,
    /// The pages drawn this frame, as they sit on screen (`onPageViewports`,
    /// RC-PDF-VIEWER-7.2).
    pub page_viewports: Vec<PdfPageViewport>,
    /// The open document, `None` while none is open (`onDocumentChange`, RC-PDF-VIEWER-11.1).
    pub document: Option<PdfDocument>,
    /// The files the document carries, empty while none is open (RC-PDF-VIEWER-12.1).
    pub attachments: Arc<[PdfAttachment]>,
    /// The file shown in place of the pages (RC-PDF-VIEWER-12.4).
    pub attachment_shown: Option<PdfAttachment>,
    /// A file to save, once, when the reader chose its Save, with its bytes, for the host to
    /// write under its name (RC-PDF-VIEWER-12.5).
    pub save_attachment: Option<PdfAttachmentFile>,
    /// A file whose bytes could not be read this frame, with the reason (`onAttachmentError`,
    /// RC-PDF-VIEWER-12.5).
    pub attachment_error: Option<(PdfAttachment, String)>,
}

/// Where a navigation request lands.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Target {
    Page(usize),
    Position(PdfPosition),
    Destination(PdfDestination),
    Reveal(PdfRevealRect),
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
enum Phase {
    #[default]
    Loading,
    Locked {
        incorrect: bool,
        pending: bool,
    },
    Failed(String),
    Open,
}

/// A page's bitmap, kept while a sharper one draws.
struct PageTexture {
    key: RenderKey,
    texture: TextureHandle,
}

/// What a toolbar without the room for everything leaves out (RC-PDF-VIEWER-6.1).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Fold {
    #[default]
    Nothing,
    /// The zoom slider.
    Slider,
    /// The zoom and the fit modes, which the menu holds then, and the word before the page field.
    Zoom,
    /// The same, with the find row on a line of its own.
    Find,
}

impl Fold {
    fn folds_zoom(self) -> bool {
        matches!(self, Self::Zoom | Self::Find)
    }
}

/// `.ui-toolbar-row { gap: 8px }`.
const TOOLBAR_GAP: f32 = 8.0;

/// The pixels a page shown at `size` points is drawn at: the screen's, fewer for a page of more
/// than [`MAX_PAGE_PIXELS`] or with a side longer than the graphics card takes (RC-PDF-VIEWER-2.1).
fn bitmap_size(ui: &Ui, size: Vec2, pixels_per_point: f32) -> [u32; 2] {
    let longest = ui.input(|input| input.max_texture_side) as f32;
    // The engine counts a bitmap's sides in 16 bits.
    let longest = longest.clamp(1.0, f32::from(u16::MAX));
    let mut pixels = size * pixels_per_point;
    let area = pixels.x * pixels.y;
    if area > MAX_PAGE_PIXELS {
        pixels *= (MAX_PAGE_PIXELS / area).sqrt();
    }
    let larger = pixels.max_elem();
    if larger > longest {
        pixels *= longest / larger;
    }
    [pixels.x, pixels.y].map(|side| side.round().clamp(1.0, longest) as u32)
}

/// The document's bytes, as a viewer holds them.
#[derive(Default)]
enum Source {
    /// The host has none yet.
    #[default]
    Missing,
    /// Shared with the host.
    Held(Arc<[u8]>),
    /// Given back while the viewer was not shown: what tells the same bytes when the host hands
    /// them in again (RC-PDF-VIEWER-1.8).
    Released { len: usize, hash: u64 },
}

impl Source {
    fn bytes(&self) -> Option<&Arc<[u8]>> {
        match self {
            Self::Held(bytes) => Some(bytes),
            Self::Missing | Self::Released { .. } => None,
        }
    }

    /// Lets the bytes go, keeping what knows them again.
    fn release(&mut self) {
        if let Self::Held(bytes) = self {
            *self = Self::Released {
                len: bytes.len(),
                hash: egui::util::hash(bytes),
            };
        }
    }

    /// Whether `given` is the document these bytes are, in whichever `Arc` they come: then the
    /// host's own is held from here on, so the same one needs no second look.
    fn accept(&mut self, given: Option<&Arc<[u8]>>) -> bool {
        match (&*self, given) {
            (Self::Held(held), Some(given)) => {
                if Arc::ptr_eq(held, given) {
                    return true;
                }
                let same = held == given;
                if same {
                    *self = Self::Held(Arc::clone(given));
                }
                same
            }
            (Self::Released { len, hash }, Some(given)) => {
                let same = *len == given.len() && *hash == egui::util::hash(given);
                if same {
                    *self = Self::Held(Arc::clone(given));
                }
                same
            }
            (Self::Missing, None) => true,
            (Self::Held(_) | Self::Released { .. }, None) | (Self::Missing, Some(_)) => false,
        }
    }
}

/// What a viewer keeps between frames.
#[derive(Default)]
struct Inner {
    engine: Engine,
    source: Source,
    lifetime: u64,
    phase: Phase,
    sizes: Vec<Vec2>,
    textures: HashMap<usize, PageTexture>,
    requested: HashSet<RenderKey>,
    failed: HashMap<usize, (RenderKey, String)>,
    /// The character maps the pages drawn so far miss, in order of name, and whether the reader
    /// closed the notice about them.
    missing_maps: Arc<[String]>,
    maps_dismissed: bool,
    own_zoom: PdfZoom,
    applied: Option<f64>,
    reported_zoom: Option<(PdfZoom, f64)>,
    current_page: usize,
    written_page: Option<usize>,
    target: Option<Target>,
    column: Column,
    offset: Vec2,
    view: Vec2,
    page_field: Option<Decimal>,
    password: String,
    /// The password field takes the focus when it next draws.
    ask_password: bool,
    wheel_travel: f32,
    position: Option<PdfPosition>,
    zoom_requested: bool,
    nudge_x: f32,
    /// What the toolbar leaves out for the rest to fit beside the menu, and the room that what goes
    /// into the menu takes in it.
    fold: Fold,
    folded_room: f32,
    texts: HashMap<usize, Arc<PageText>>,
    text_requested: HashSet<usize>,
    text_failed: HashSet<usize>,
    find: FindState,
    selection: Option<Selection>,
    reported_selection: Option<PdfSelection>,
    menu: Option<OpenMenu>,
    navigation: Navigation,
    destination_seen: Option<String>,
    revealed: Option<PdfRevealRect>,
    sidebar: sidebar::SidebarState,
    /// What the viewer read and shows of the files the document carries.
    files: attachments::FilesState,
    /// The reader's quarter turns, and those the column was laid out at.
    turns: Turns,
    laid_turns: Turns,
    /// The password that opened the document, to open it again after a release.
    unlocked: Option<String>,
    /// The engine and what it made were given back while the viewer was not shown.
    released: bool,
}

impl Inner {
    /// Ends the current document lifetime and starts the next with `source`
    /// (RC-PDF-VIEWER-1.1).
    fn load(&mut self, ctx: &Context, source: Option<&Arc<[u8]>>) {
        let mut find = std::mem::take(&mut self.find);
        find.reset();
        let mut sidebar = std::mem::take(&mut self.sidebar);
        sidebar.reset();
        self.files.show_picture(ctx, None);
        // What outlives a document; everything else starts afresh.
        *self = Self {
            engine: std::mem::take(&mut self.engine),
            source: source.cloned().map_or(Source::Missing, Source::Held),
            lifetime: self.lifetime + 1,
            own_zoom: self.own_zoom,
            reported_zoom: self.reported_zoom,
            written_page: self.written_page,
            view: self.view,
            page_field: self.page_field.take(),
            wheel_travel: self.wheel_travel,
            zoom_requested: self.zoom_requested,
            nudge_x: self.nudge_x,
            fold: self.fold,
            folded_room: self.folded_room,
            find,
            reported_selection: self.reported_selection.take(),
            sidebar,
            ..Self::default()
        };
        match source {
            Some(bytes) => self
                .engine
                .open(ctx, self.lifetime, Arc::clone(bytes), None),
            None => self.engine.release(),
        }
    }

    /// Gives back the document's bytes, everything the engine made and the engine itself, keeping
    /// the reader's place, choices and find, for a viewer that is not shown (RC-PDF-VIEWER-1.8).
    fn release(&mut self, ctx: &Context) {
        self.engine.release();
        self.files.release(ctx);
        self.source.release();
        self.textures = HashMap::new();
        self.sidebar.thumbs = HashMap::new();
        self.requested.clear();
        self.texts = HashMap::new();
        self.text_requested.clear();
        if let Phase::Locked { pending, .. } = &mut self.phase {
            // The answer to a password being tried is lost: the reader tries it again.
            *pending = false;
        }
        self.released = true;
    }

    /// Opens the document again in the same lifetime after a [`Self::release`]: the pages in view
    /// are asked for again as a new page is.
    fn resume(&mut self, ctx: &Context) {
        self.released = false;
        if matches!(self.phase, Phase::Loading | Phase::Open)
            && let Some(bytes) = self.source.bytes().cloned()
        {
            self.engine
                .open(ctx, self.lifetime, bytes, self.unlocked.clone());
            self.files.resume(ctx, &mut self.engine);
        }
    }
}

impl Inner {
    /// Adds the character maps a page misses to those of the document; a new one shows the
    /// notice again (RC-PDF-VIEWER-2.7).
    fn note_missing_maps(&mut self, names: BTreeSet<String>) {
        if names.iter().all(|name| self.missing_maps.contains(name)) {
            return;
        }
        let all: BTreeSet<String> = self.missing_maps.iter().cloned().chain(names).collect();
        self.missing_maps = all.into_iter().collect();
        self.maps_dismissed = false;
    }

    /// Each page's size as displayed, at the reader's turns.
    fn shown_sizes(&self) -> Vec<Vec2> {
        self.sizes
            .iter()
            .map(|size| self.turns.size(*size))
            .collect()
    }

    /// A rectangle of a page's text or links, in the page's unturned points, on the page as
    /// displayed.
    fn turned(&self, page: usize, rect: Rect) -> Rect {
        self.sizes
            .get(page)
            .map_or(rect, |size| self.turns.rect(rect, *size))
    }

    /// A rectangle of a page's text, in the page's unturned points, where `page` shows it at
    /// `scale`.
    fn on_page(&self, index: usize, rect: Rect, page: Rect, scale: f32) -> Rect {
        let rect = self.turned(index, rect);
        Rect::from_min_size(page.min + rect.min.to_vec2() * scale, rect.size() * scale)
    }

    /// A destination, in the page's unturned points, on the page as displayed; a side it does
    /// not give stays unset unless the turn brings the other one there.
    fn turned_target(&self, target: Target) -> Target {
        let Target::Destination(PdfDestination { page, left, top }) = target else {
            return target;
        };
        if self.turns == Turns::default() || (left.is_none() && top.is_none()) {
            return target;
        }
        let Some(size) = self.sizes.get(page) else {
            return target;
        };
        let at = self
            .turns
            .point(pos2(left.unwrap_or(0.0), top.unwrap_or(0.0)), *size);
        Target::Destination(PdfDestination {
            page,
            left: Some(at.x),
            top: Some(at.y),
        })
    }

    /// A point of a page as displayed, in the page's unturned points.
    fn unturned(&self, page: usize, point: egui::Pos2) -> egui::Pos2 {
        self.sizes
            .get(page)
            .map_or(point, |size| self.turns.unpoint(point, *size))
    }
}

type Shared = Arc<Mutex<Inner>>;
type SelectionMenu<'a> = Box<dyn FnMut(&PdfSelection) -> PdfMenuEntries + 'a>;
type PageMenu<'a> = Box<dyn FnMut(&PdfPageSpot) -> PdfMenuEntries + 'a>;
type PageOverlay<'a> = Box<dyn FnMut(&mut Ui, PdfPageViewport) + 'a>;
type AttachmentReader<'a> = Box<dyn FnMut(&mut Ui, &PdfAttachmentFile) -> bool + 'a>;

/// A PDF reader: the document's pages drawn in a scrolling column under a toolbar of zoom, fit
/// modes and page navigation (RC-PDF-VIEWER-1 to 4).
///
/// The document comes as its bytes; a new `Arc` is a new document, and `None` keeps the viewer
/// loading, for a host still fetching them. Pages draw off the UI thread natively and a page a
/// frame on the web, and only the pages near the view draw.
///
/// ```no_run
/// # egui::__run_test_ui(|ui| {
/// use std::sync::Arc;
/// use rusty_components::PdfViewer;
/// let bytes: Arc<[u8]> = Arc::from(std::fs::read("report.pdf").unwrap_or_default());
/// let viewer = PdfViewer::new("report", Some(&bytes)).label("Report").show(ui);
/// if let Some(page) = viewer.page_changed {
///     // The reader moved to `page`.
/// }
/// # });
/// ```
#[must_use = "show it with `.show(ui)`"]
pub struct PdfViewer<'a> {
    id_salt: Id,
    source: Option<&'a Arc<[u8]>>,
    label: String,
    zoom: Option<&'a mut PdfZoom>,
    default_zoom: PdfZoom,
    zoom_levels: Option<Vec<f64>>,
    page: Option<&'a mut usize>,
    default_page: usize,
    default_sidebar_open: bool,
    search_query: Option<&'a mut String>,
    search_options: Option<&'a mut PdfSearchOptions>,
    match_index: Option<&'a mut usize>,
    find_controls: bool,
    selection_menu: Option<SelectionMenu<'a>>,
    page_menu: Option<PageMenu<'a>>,
    destination: Option<&'a str>,
    reveal_rect: Option<PdfRevealRect>,
    page_overlay: Option<PageOverlay<'a>>,
    attachment_reader: Option<AttachmentReader<'a>>,
}

impl<'a> PdfViewer<'a> {
    /// A viewer of `source`, keyed by `id_salt`.
    pub fn new(
        id_salt: impl std::hash::Hash + std::fmt::Debug,
        source: Option<&'a Arc<[u8]>>,
    ) -> Self {
        Self {
            id_salt: Id::unique(("pdf-viewer", id_salt)),
            source,
            label: strings::DOCUMENT.to_owned(),
            zoom: None,
            default_zoom: PdfZoom::default(),
            zoom_levels: None,
            page: None,
            default_page: 0,
            default_sidebar_open: false,
            search_query: None,
            search_options: None,
            match_index: None,
            find_controls: true,
            selection_menu: None,
            page_menu: None,
            destination: None,
            reveal_rect: None,
            page_overlay: None,
            attachment_reader: None,
        }
    }

    setters! {
        /// The document's name: the page scroller's name and the toolbar's ("{label} controls").
        label(label: impl Into<String>) = label.into();
        /// The zoom, held by the caller: requests write it and report in
        /// [`PdfViewerResponse::zoom_changed`] (RC-PDF-VIEWER-3.1).
        zoom(zoom: &'a mut PdfZoom) = Some(zoom);
        /// The zoom the viewer opens at when the caller does not hold it (fit page width by
        /// default, RC-PDF-VIEWER-3.2).
        default_zoom(zoom: PdfZoom) = zoom;
        /// The zoom ladder: at least two finite, positive, strictly increasing percentages, else the
        /// default 25% grid from 25% to 1000% (RC-PDF-VIEWER-3.7).
        zoom_levels(levels: impl Into<Vec<f64>>) = Some(levels.into());
        /// The page the reader is on, zero-based, held by the caller: a new value goes there, and
        /// the reader's moves write it (RC-PDF-VIEWER-4.3).
        page(page: &'a mut usize) = Some(page);
        /// The page a document opens at without [`Self::page`] (RC-PDF-VIEWER-4.4).
        default_page(page: usize) = page;
        /// The find's query, held by the caller: the find runs on it and the find box shows it
        /// (RC-PDF-VIEWER-5.4).
        search_query(query: &'a mut String) = Some(query);
        /// The find's options, held by the caller (RC-PDF-VIEWER-5.7).
        search_options(options: &'a mut PdfSearchOptions) = Some(options);
        /// The current match, held by the caller: a new value, taken modulo the number of matches,
        /// becomes current and is brought into view; the find's steps write it
        /// (RC-PDF-VIEWER-5.5).
        match_index(index: &'a mut usize) = Some(index);
        /// Whether the toolbar draws the find row (on by default). Off, the caller drives the find
        /// with [`Self::search_query`] and [`Self::match_index`] and reads
        /// [`PdfViewerResponse::search`], results included (RC-PDF-VIEWER-5.6, 5.9).
        find_controls(shown: bool) = shown;
        /// Entries after Copy in the context menu over a selection, keyed for
        /// [`PdfViewerResponse::menu_action`] (`getSelectionMenuItems`, RC-PDF-VIEWER-8.3).
        selection_menu(entries: impl FnMut(&PdfSelection) -> PdfMenuEntries + 'a)
            = Some(Box::new(entries));
        /// Entries of the context menu over a page without a selection; none opens no menu
        /// (`getPageMenuItems`, RC-PDF-VIEWER-8.4).
        page_menu(entries: impl FnMut(&PdfPageSpot) -> PdfMenuEntries + 'a)
            = Some(Box::new(entries));
        /// A named destination of the document to go to: each new name goes there once, also when
        /// a document opens with it; a name the document does not define does nothing
        /// (RC-PDF-VIEWER-4.5).
        destination(name: Option<&'a str>) = name;
        /// A rectangle of a page to bring into view, each time it changes value; a new document
        /// reveals it again (RC-PDF-VIEWER-7.3).
        reveal_rect(reveal: Option<PdfRevealRect>) = reveal;
        /// Opens the sidebar with the viewer (`defaultSidebarOpen`, RC-PDF-VIEWER-10.1).
        default_sidebar_open(open: bool) = open;
        /// The caller's content over each page drawn, laid out in the page's rectangle on screen
        /// (`renderPageOverlay`, RC-PDF-VIEWER-7.1).
        page_overlay(overlay: impl FnMut(&mut Ui, PdfPageViewport) + 'a) = Some(Box::new(overlay));
        /// The caller's reader of the files the viewer does not open itself (3D models and every
        /// file but PDFs and pictures): it draws the file in the space it is given and returns
        /// whether it did; `false`, or no reader, shows that the file cannot be shown here
        /// (`renderAttachment`, RC-PDF-VIEWER-12.4).
        attachment_reader(read: impl FnMut(&mut Ui, &PdfAttachmentFile) -> bool + 'a)
            = Some(Box::new(read));
    }

    /// Draws the viewer in the space it is given.
    pub fn show(mut self, ui: &mut Ui) -> PdfViewerResponse {
        let id = ui.make_persistent_id(self.id_salt);
        let shared: Shared = ui.data_mut(|data| {
            data.get_temp_mut_or_insert_with(id, || Arc::new(Mutex::new(Inner::default())))
                .clone()
        });
        crate::common::hidden::release_when_hidden(ui.ctx(), id, release::release);
        let mut inner = shared.lock().unwrap_or_else(PoisonError::into_inner);
        let mut out = Report::default();
        if !inner.sidebar.seeded {
            inner.sidebar.seeded = true;
            inner.sidebar.open = self.default_sidebar_open;
        }
        let same_source = inner.source.accept(self.source) && inner.lifetime > 0;
        if !same_source {
            inner.own_zoom = self.default_zoom;
            inner.load(ui.ctx(), self.source);
            // A closed document takes its selection with it (RC-PDF-VIEWER-11.3).
            Self::report_selection(&mut inner, &mut out);
        } else if inner.released {
            inner.resume(ui.ctx());
        }
        let searching = inner.find.pending;
        self.receive(ui, id, &mut inner, &mut out);
        self.take_search(&mut inner);
        self.take_destination(&mut inner);
        self.take_reveal(&mut inner);
        // A caller's page other than the one last written goes there (RC-PDF-VIEWER-4.3).
        if inner.phase == Phase::Open
            && let Some(page) = self.page.as_deref().copied()
            && inner.written_page.is_some_and(|written| written != page)
        {
            inner.target = Some(Target::Page(page.min(inner.sizes.len().saturating_sub(1))));
        }
        let levels = resolve_zoom_levels(self.zoom_levels.as_deref());
        let theme = Theme::of(ui);
        let rect = ui.available_rect_before_wrap();
        let frame = Frame::new()
            .fill(theme.canvas())
            .stroke(Stroke::new(1.0, theme.border()))
            .corner_radius(radius(theme.tokens.radius));
        let response = ui
            .scope_builder(
                crate::common::column_in(rect).id_salt(id.with("root")),
                |ui| {
                    frame
                        .show(ui, |ui| {
                            ui.set_min_size(ui.available_size());
                            ui.spacing_mut().item_spacing = Vec2::ZERO;
                            // A file takes the toolbar's and the pages' place; they keep the
                            // reader's place meanwhile (RC-PDF-VIEWER-12.4).
                            if let Some(index) =
                                inner.files.shown.filter(|_| inner.phase == Phase::Open)
                            {
                                self.attachment_view(ui, id, &mut inner, index);
                                // The find goes on behind it, for a caller that drives it.
                                self.update_search(ui.ctx(), &mut inner, &[], &mut out);
                            } else {
                                inner.files.show_picture(ui.ctx(), None);
                                self.toolbar(ui, id, &mut inner, &levels, &mut out);
                                Self::maps_notice(ui, id, &mut inner);
                                self.stage(ui, id, &mut inner, &levels, &mut out);
                            }
                        })
                        .response
                },
            )
            .inner;
        if inner.files.shown.is_none() {
            self.keys(ui, id, &mut inner, &levels, rect);
        }
        let response = response.interact(Sense::hover());
        let ready = inner.phase == Phase::Open;
        if ready {
            let current = inner.current_page;
            if let Some(page) = self.page.as_deref_mut() {
                *page = current;
            }
            inner.written_page = Some(current);
        }
        let status = match &inner.phase {
            Phase::Loading => PdfStatus::Loading,
            Phase::Locked { .. } => PdfStatus::Locked,
            Phase::Failed(reason) => PdfStatus::Failed(reason.clone()),
            Phase::Open => PdfStatus::Open,
        };
        let zoom_percent = inner.applied.unwrap_or(100.0);
        self.give_search(&mut inner);
        // The worker asks for a frame with each answer; on the web, where it shares the
        // application's thread, the pages' texts are read between frames.
        let reading = cfg!(target_arch = "wasm32") && ready && inner.find.pending;
        // The match to show waits while a file stands in the pages' place.
        let reveals = inner.find.reveal && inner.files.shown.is_none();
        if reveals || inner.find.pending != searching || reading {
            ui.ctx().request_repaint();
        }
        let search = self.search_report(&mut inner);
        let files = inner.files.take_reports();
        if files.more {
            ui.ctx().request_repaint();
        }
        PdfViewerResponse {
            response,
            status,
            page_count: inner.sizes.len(),
            current_page: inner.current_page,
            page_changed: out.page_changed,
            zoom_changed: out.zoom_changed,
            zoom_percent,
            error: out.error,
            page_error: out.page_error,
            visible_position: out.visible_position,
            missing_character_maps: Arc::clone(&inner.missing_maps),
            drawing: ready && inner.requested.iter().any(|key| !key.thumbnail),
            sidebar_open: ready && inner.sidebar.open,
            rotation: inner.turns.degrees(),
            rotation_changed: out.rotation_changed,
            download: out.download.take(),
            search,
            query_changed: out.query_changed,
            options_changed: out.options_changed,
            match_changed: out.match_changed,
            selection: inner.reported_selection.clone(),
            selection_changed: out.selection_changed,
            page_click: out.page_click,
            menu_action: out.menu_action,
            link_followed: out.link_followed,
            outline: Arc::clone(&inner.navigation.outline),
            page_viewports: std::mem::take(&mut out.page_viewports),
            document: ready.then(|| PdfDocument::new(ui.ctx(), &shared, &inner)),
            attachments: Arc::clone(&inner.navigation.attachments),
            attachment_shown: inner
                .files
                .shown
                .and_then(|index| inner.navigation.attachments.get(index).cloned()),
            save_attachment: files.save,
            attachment_error: files.error,
        }
    }

    /// The zoom in effect: the caller's, or the viewer's own.
    fn zoom_value(&self, inner: &Inner) -> PdfZoom {
        match self.zoom.as_deref().copied().unwrap_or(inner.own_zoom) {
            // No number: it would never equal the zoom reported last.
            PdfZoom::Percent(percent) if percent.is_nan() => PdfZoom::Percent(100.0),
            zoom @ (PdfZoom::Percent(_) | PdfZoom::PageWidth | PdfZoom::PageFit) => zoom,
        }
    }

    /// Requests a zoom: the caller's value or the viewer's own takes it, and it is reported
    /// (RC-PDF-VIEWER-3.1).
    fn request_zoom(&mut self, inner: &mut Inner, zoom: PdfZoom) {
        if let Some(held) = self.zoom.as_deref_mut() {
            *held = zoom;
        } else {
            inner.own_zoom = zoom;
        }
        inner.zoom_requested = true;
    }

    /// Takes what the engine finished.
    fn receive(&self, ui: &Ui, id: Id, inner: &mut Inner, out: &mut Report) {
        for Done { lifetime, answer } in inner.engine.poll(ui.ctx()) {
            if lifetime != inner.lifetime {
                continue;
            }
            match answer {
                Answer::Opened(result) => match result {
                    // Open again after a release: the reader's place is kept.
                    Ok(_) if inner.phase == Phase::Open => {}
                    Ok((sizes, navigation)) => {
                        inner.sizes = sizes;
                        inner.navigation = navigation;
                        inner.phase = Phase::Open;
                        inner.password.clear();
                        let page = self.page.as_deref().copied().unwrap_or(self.default_page);
                        inner.target =
                            Some(Target::Page(page.min(inner.sizes.len().saturating_sub(1))));
                        inner.written_page = None;
                    }
                    Err(OpenError::Locked) => {
                        let tried = matches!(inner.phase, Phase::Locked { pending: true, .. });
                        inner.phase = Phase::Locked {
                            incorrect: tried,
                            pending: false,
                        };
                        inner.ask_password = true;
                    }
                    Err(OpenError::Invalid(reason)) => {
                        inner.phase = Phase::Failed(reason.clone());
                        out.error = Some(reason);
                    }
                },
                Answer::Rendered {
                    key,
                    missing_maps,
                    result,
                } => {
                    inner.note_missing_maps(missing_maps);
                    if !inner.requested.remove(&key) {
                        continue;
                    }
                    if key.thumbnail {
                        // A thumbnail that fails to draw stays white paper.
                        if let Ok(image) = result {
                            let texture = ui.ctx().load_texture(
                                format!("{id:?}-thumbnail-{}", key.page),
                                image,
                                TextureOptions::LINEAR,
                            );
                            inner.sidebar.failed.remove(&key.page);
                            inner
                                .sidebar
                                .thumbs
                                .insert(key.page, PageTexture { key, texture });
                        } else {
                            inner.sidebar.failed.insert(key.page, key);
                        }
                        continue;
                    }
                    match result {
                        Ok(image) => {
                            let texture = ui.ctx().load_texture(
                                format!("{id:?}-page-{}", key.page),
                                image,
                                TextureOptions::LINEAR,
                            );
                            inner.failed.remove(&key.page);
                            inner
                                .textures
                                .insert(key.page, PageTexture { key, texture });
                        }
                        Err(reason) => {
                            out.page_error = Some((key.page, reason.clone()));
                            inner.failed.insert(key.page, (key, reason));
                        }
                    }
                }
                Answer::Text { page, result } => {
                    inner.text_requested.remove(&page);
                    match result {
                        Ok(text) => {
                            inner.texts.insert(page, text);
                        }
                        Err(_) => {
                            inner.text_failed.insert(page);
                        }
                    }
                }
                Answer::File { stream, result } => Self::receive_file(inner, stream, result),
            }
        }
    }

    /// The toolbar: zoom, fit modes, page navigation and the find in one scrolling row
    /// (RC-PDF-VIEWER-6.1).
    fn toolbar(
        &mut self,
        ui: &mut Ui,
        id: Id,
        inner: &mut Inner,
        levels: &[f64],
        out: &mut Report,
    ) {
        let theme = Theme::of(ui);
        let ready = inner.phase == Phase::Open;
        let members = crate::common::access::Members::of(ui);
        let toolbar = Frame::new()
            .inner_margin(Margin::symmetric(8, 4))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                let row = vec2(ui.available_width(), ui.spacing().interact_size.y);
                let roves = rove::begin(ui, id, rove::Rove::default());
                let finds_below = self.find_controls && inner.fold == Fold::Find;
                ui.allocate_ui_with_layout(row, Layout::left_to_right(Align::Center), |ui| {
                    // `.ui-toolbar-row { gap: 8px }`
                    ui.spacing_mut().item_spacing.x = TOOLBAR_GAP;
                    // The menu keeps its place in sight: after the controls, or at the end.
                    let menu = Size::Sm.control_height(theme.tokens) + 1.0 + TOOLBAR_GAP * 2.0;
                    let room = (row.x - menu).max(0.0);
                    self.scrolling_controls(ui, id, room, |viewer, ui| {
                        let toggle = Button::icon(Glyph::ViewColumns, strings::SIDEBAR)
                            .variant(Variant::Ghost)
                            .size(Size::Sm)
                            .selected(ready && inner.sidebar.open)
                            .enabled(ready);
                        if ui.add(toggle).clicked() {
                            inner.sidebar.open = !inner.sidebar.open;
                        }
                        let slider = ZoomControl::slider_room(Size::Sm);
                        let start = ui.cursor().left();
                        if !inner.fold.folds_zoom() {
                            viewer.zoom_group(ui, inner, levels, ready);
                            group_start(ui);
                        }
                        let mut foldable = ui.cursor().left() - start;
                        foldable += Self::page_group(ui, inner, ready);
                        match inner.fold {
                            Fold::Nothing => inner.folded_room = foldable - slider,
                            Fold::Slider => inner.folded_room = foldable,
                            Fold::Zoom | Fold::Find => {}
                        }
                        // The room of everything but the slider and the find row.
                        let mut used = ui.min_rect().width();
                        let [least, most] = if viewer.find_controls {
                            used += TOOLBAR_GAP * 2.0 + 1.0;
                            [find::FIND_ROW_LEAST, find::FIND_ROW_WIDTH]
                        } else {
                            [0.0; 2]
                        };
                        if viewer.find_controls && !finds_below {
                            group_start(ui);
                            Self::find_group(ui, inner, out, (room - used).clamp(least, most));
                        }
                        used += match inner.fold {
                            Fold::Nothing => -slider,
                            Fold::Slider => 0.0,
                            Fold::Zoom | Fold::Find => inner.folded_room,
                        };
                        let fold = if used + slider + most <= room + 0.5 {
                            Fold::Nothing
                        } else if used + least <= room + 0.5 {
                            Fold::Slider
                        } else if used - inner.folded_room + least <= room + 0.5 {
                            Fold::Zoom
                        } else {
                            Fold::Find
                        };
                        if inner.fold != fold {
                            inner.fold = fold;
                            crate::common::lay_out_again(ui.ctx(), true, "a PDF toolbar measured");
                        }
                    });
                    group_start(ui);
                    self.commands(ui, inner, levels, ready, out);
                });
                if finds_below {
                    ui.add_space(4.0);
                    Self::find_group(ui, inner, out, row.x.min(find::FIND_ROW_WIDTH));
                }
                roves.end(ui);
            });
        toolbar.response.describe(&|| {
            egui::WidgetInfo::labeled(
                egui::Role::Toolbar,
                true,
                strings::controls_for(&self.label),
            )
        });
        members.join(&toolbar.response);
        let bottom = toolbar.response.rect.bottom();
        let line = Rect::from_x_y_ranges(toolbar.response.rect.x_range(), bottom - 1.0..=bottom);
        ui.painter().rect_filled(line, 0.0, theme.border());
    }

    /// The toolbar's controls before its menu, in at most `room`: those past it scroll, by the wheel
    /// too, and fade out where more follow.
    fn scrolling_controls(
        &mut self,
        ui: &mut Ui,
        id: Id,
        room: f32,
        controls: impl FnOnce(&mut Self, &mut Ui),
    ) {
        ui.scope(|ui| {
            ui.style_mut().always_scroll_the_only_direction = true;
            ui.spacing_mut().scroll.fade.strength = 1.0;
            let strip = ScrollArea::horizontal()
                .id_salt(id.with("toolbar-scroll"))
                .max_width(room)
                .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
                .show(ui, |ui| {
                    let row = vec2(0.0, ui.spacing().interact_size.y);
                    let layout = Layout::left_to_right(Align::Center);
                    ui.allocate_ui_with_layout(row, layout, |ui| controls(self, ui));
                });
            crate::common::hold_strip_wheel(ui, &strip, 0);
        });
    }

    fn zoom_group(&mut self, ui: &mut Ui, inner: &mut Inner, levels: &[f64], ready: bool) {
        let mut percent = inner.applied.unwrap_or(100.0).round();
        let zoom = ZoomControl::new(&mut percent)
            .levels(levels.to_vec())
            .size(Size::Sm)
            .enabled(ready)
            .slider(inner.fold == Fold::Nothing)
            .show(ui);
        if let Some(requested) = zoom.requested {
            // A step from a fit lands on the next level from the zoom it applies.
            let applied = inner.applied.unwrap_or(100.0);
            let level = if (requested - percent).abs() < f64::EPSILON {
                requested
            } else {
                find_next_zoom_level(levels, applied, requested > applied.round())
                    .unwrap_or(requested)
            };
            self.request_zoom(inner, PdfZoom::Percent(level));
        }
        let current = self.zoom_value(inner);
        for (fit, glyph, label) in [
            (PdfZoom::PageWidth, Glyph::PageFitWidth, strings::FIT_WIDTH),
            (PdfZoom::PageFit, Glyph::Document, strings::FIT_PAGE),
        ] {
            let button = Button::icon(glyph, label)
                .variant(Variant::Ghost)
                .size(Size::Sm)
                .selected(current == fit)
                .enabled(ready);
            if ui.add(button).clicked() {
                self.request_zoom(inner, fit);
            }
        }
    }

    /// Previous page, the page field, the total and next page (RC-PDF-VIEWER-4.1, 4.2). Answers the
    /// room that the word before the field takes.
    fn page_group(ui: &mut Ui, inner: &mut Inner, ready: bool) -> f32 {
        let theme = Theme::of(ui);
        let count = inner.sizes.len();
        let current = inner.current_page;
        let previous = Button::icon(Glyph::ChevronUp, strings::PREVIOUS_PAGE)
            .variant(Variant::Ghost)
            .size(Size::Sm)
            .enabled(ready && current > 0)
            .focusable_when_disabled(ready);
        if ui.add(previous).clicked() && current > 0 {
            inner.target = Some(Target::Page(current - 1));
        }
        // `.ui-pdf-viewer__page-field { gap: 6px }`
        ui.spacing_mut().item_spacing.x = 6.0;
        let start = ui.cursor().left();
        if !inner.fold.folds_zoom() {
            ui.label(
                crate::common::rich(
                    &theme,
                    strings::PAGE,
                    theme.font(theme.tokens.font_size_sm, rusty_theme::Weight::Regular),
                )
                .color(theme.muted()),
            );
        }
        let word = ui.cursor().left() - start;
        let shown = Decimal::from(u32::try_from(current + 1).unwrap_or(u32::MAX));
        let field_id = ui.make_persistent_id("pdf-page-field");
        let editing = ui.memory(|memory| memory.has_focus(field_id));
        if !editing || inner.page_field.is_none() {
            inner.page_field = Some(shown);
        }
        // A field lays itself out from its top: give it a slot as tall as its control so the row
        // centres it with the buttons.
        let slot = vec2(48.0, Size::Sm.control_height(theme.tokens));
        let page_field = &mut inner.page_field;
        let (slot_rect, _) = ui.allocate_exact_size(slot, Sense::hover());
        let mut slot_ui = ui.new_child(crate::common::column_in(slot_rect));
        let field = NumberField::new(strings::PAGE, page_field)
            .id_salt(field_id)
            .committed_value(Some(shown))
            .min(1)
            .max(u32::try_from(count.max(1)).unwrap_or(u32::MAX))
            .grouping(false)
            .label_layout(LabelLayout::ControlOnly)
            .size(Size::Sm)
            // `.ui-pdf-viewer__page-input { width: 48px }`
            .width(48.0)
            .enabled(ready)
            .show(&mut slot_ui);
        if field.committed
            && let Some(page) = inner
                .page_field
                .and_then(|value| value.to_scaled(0))
                .and_then(|number| usize::try_from(number).ok())
        {
            inner.target = Some(Target::Page(page.clamp(1, count.max(1)) - 1));
        }
        ui.label(
            crate::common::rich(
                &theme,
                strings::of_total(count),
                theme.font(theme.tokens.font_size_sm, rusty_theme::Weight::Regular),
            )
            .color(theme.muted()),
        );
        ui.spacing_mut().item_spacing.x = 8.0;
        let next = Button::icon(Glyph::ChevronDown, strings::NEXT_PAGE)
            .variant(Variant::Ghost)
            .size(Size::Sm)
            .enabled(ready && current + 1 < count)
            .focusable_when_disabled(ready);
        if ui.add(next).clicked() && current + 1 < count {
            inner.target = Some(Target::Page(current + 1));
        }
        word
    }

    /// The notice under the toolbar that text is missing, with the character maps the document
    /// names and this build does not have, until the reader closes it (RC-PDF-VIEWER-2.7).
    fn maps_notice(ui: &mut Ui, id: Id, inner: &mut Inner) {
        if inner.missing_maps.is_empty() || inner.maps_dismissed {
            return;
        }
        let notice = Banner::new(id.with("missing-maps"))
            .tone(Tone::Warning)
            .description(strings::maps_missing(&inner.missing_maps.join(", ")))
            .dismissible(true)
            .show(ui);
        inner.maps_dismissed = notice.dismissed;
    }

    /// The stage under the toolbar: the page scroller, covered while loading, with the error or
    /// the password form over it (RC-PDF-VIEWER-1.3, 1.4, 1.6).
    fn stage(&mut self, ui: &mut Ui, id: Id, inner: &mut Inner, levels: &[f64], out: &mut Report) {
        let stage = ui.available_rect_before_wrap();
        let loading = inner.phase == Phase::Loading;
        let mut pages = stage;
        if inner.phase == Phase::Open && inner.sidebar.open {
            pages.min.x = Self::sidebar(ui, id, inner, stage, out).min(stage.right());
        } else {
            Self::drop_thumbnails(inner);
        }
        let mut child = ui.new_child(crate::common::column_in(pages).id_salt(id.with("stage")));
        let ((), _) = LoadingRegion::new(id.with("loading"))
            .loading(loading)
            .show(&mut child, |ui| {
                ui.set_min_size(pages.size());
                self.scroller(ui, id, inner, levels, out);
            });
        ui.allocate_rect(stage, Sense::hover());
        let over = stage.shrink(16.0);
        match inner.phase.clone() {
            Phase::Failed(_) => {
                let mut child = ui.new_child(
                    UiBuilder::new()
                        .id_salt(id.with("error"))
                        // `.ui-pdf-viewer__stage > .ui-inline-error { inset: 16px 16px auto }`
                        .max_rect(over)
                        .layout(Layout::top_down(Align::Min)),
                );
                let theme = Theme::of(&child);
                Frame::new()
                    .fill(theme.raised())
                    .inner_margin(Margin::same(8))
                    .corner_radius(radius(theme.tokens.radius))
                    .show(&mut child, |ui| {
                        if InlineError::new(strings::DOCUMENT_FAILED)
                            .retry()
                            .show(ui)
                            .retry
                        {
                            let source = inner.source.bytes().cloned();
                            inner.load(ui.ctx(), source.as_ref());
                        }
                    });
            }
            Phase::Locked { incorrect, pending } => {
                Self::password_form(ui, id, inner, over, incorrect, pending);
            }
            Phase::Loading | Phase::Open => {}
        }
    }

    /// The password form over the stage (RC-PDF-VIEWER-1.6).
    fn password_form(
        ui: &mut Ui,
        id: Id,
        inner: &mut Inner,
        over: Rect,
        incorrect: bool,
        pending: bool,
    ) {
        // `.ui-pdf-viewer__password { inset: 16px 16px auto; max-width: 320px; margin-inline: auto }`
        let width = over.width().min(320.0);
        let at = Rect::from_min_size(
            pos2(over.center().x - width / 2.0, over.top()),
            vec2(width, over.height()),
        );
        let mut child = ui.new_child(crate::common::column_in(at).id_salt(id.with("password")));
        let theme = Theme::of(&child);
        let mut submit = false;
        overlay_frame(&theme)
            // `padding: 16px; gap: 12px`
            .inner_margin(Margin::same(16))
            .show(&mut child, |ui| {
                ui.spacing_mut().item_spacing.y = 12.0;
                ui.set_width(width - 32.0);
                let field = TextField::new(strings::PASSWORD, &mut inner.password)
                    .kind(TextFieldType::Password)
                    .description(strings::PASSWORD_REQUIRED)
                    .error(incorrect.then_some(strings::PASSWORD_INCORRECT))
                    .id_salt(id.with("password-field"))
                    .show(ui);
                // The reader types the password at once, unless they type elsewhere. A field out of sight
                // would scroll the page to itself.
                let in_sight = ui.clip_rect().contains_rect(field.response.rect);
                let asks = std::mem::take(&mut inner.ask_password) && in_sight;
                if asks && !ui.ctx().text_edit_focused() {
                    field.response.request_focus();
                }
                if field.changed && incorrect {
                    inner.phase = Phase::Locked {
                        incorrect: false,
                        pending,
                    };
                }
                submit |= field.committed.is_some()
                    || (field.response.has_focus() || field.response.lost_focus())
                        && ui.input(|input| input.key_pressed(Key::Enter));
                submit |= ui
                    .add(Button::new(strings::OPEN_DOCUMENT).pending(pending))
                    .clicked();
            });
        if submit
            && !pending
            && let Some(bytes) = inner.source.bytes().cloned()
        {
            inner.phase = Phase::Locked {
                incorrect: false,
                pending: true,
            };
            let password = inner.password.clone();
            inner.unlocked = Some(password.clone());
            inner
                .engine
                .open(ui.ctx(), inner.lifetime, bytes, Some(password));
        }
    }

    /// The focusable page scroller and the pages in it (RC-PDF-VIEWER-2.1, 2.3, 3.3).
    fn scroller(
        &mut self,
        ui: &mut Ui,
        id: Id,
        inner: &mut Inner,
        levels: &[f64],
        out: &mut Report,
    ) {
        let theme = Theme::of(ui);
        let area = ui.available_rect_before_wrap();
        ui.painter().rect_filled(area, 0.0, theme.surface());
        let view = if inner.view == Vec2::ZERO {
            area.size()
        } else {
            inner.view
        };
        let zoom = self.zoom_value(inner);
        let available = (view - Vec2::splat(2.0 * PADDING)).max(Vec2::ZERO);
        let percent = resolve_zoom_percent(
            zoom,
            levels,
            zoom::largest_page(&inner.shown_sizes()),
            Some(available),
        );
        let scale = zoom_scale(percent);
        let column = Column::new(&inner.shown_sizes(), scale, view.x);
        let ready = inner.phase == Phase::Open;
        let mut offset = None;
        if ready {
            let turned = inner.laid_turns != inner.turns;
            inner.laid_turns = inner.turns;
            if let Some(previous) = inner.applied
                && ((previous - percent).abs() > 1e-9 || turned)
                && !inner.column.pages.is_empty()
                && inner.target.is_none()
            {
                // A zoom or a turn keeps the reader's place: the page at the top, the depth into
                // it and the view's horizontal centre (RC-PDF-VIEWER-3.3, 9.2).
                let position = inner.column.position_at(inner.offset.y);
                let centre = (inner.offset.x + view.x / 2.0) / inner.column.size.x.max(1.0);
                offset = Some(vec2(
                    centre * column.size.x - view.x / 2.0,
                    column.offset_of(position),
                ));
            }
            let reported = (zoom, percent);
            let differs = inner
                .reported_zoom
                .is_none_or(|(z, p)| z != zoom || (p - percent).abs() > 1e-9);
            if std::mem::take(&mut inner.zoom_requested) || differs {
                out.zoom_changed = Some(reported);
                inner.reported_zoom = Some(reported);
            }
            inner.applied = Some(percent);
            if let Some(revealed) = Self::reveal_offset(inner, &column, view) {
                offset = Some(revealed);
            }
            if let Some(target) = inner.target.take() {
                let x = offset.map_or(inner.offset.x, |o| o.x) + std::mem::take(&mut inner.nudge_x);
                let y = match target {
                    Target::Page(page) => Some(column.landing(page)),
                    Target::Position(position) => Some(column.offset_of(position)),
                    Target::Destination(_) | Target::Reveal(_) => None,
                };
                offset = if let Some(y) = y {
                    Some(vec2(x, y))
                } else {
                    let target = inner.turned_target(target);
                    links::landing(&column, target, vec2(x, inner.offset.y), view).or(offset)
                };
            }
        }
        // A mouse drag selects text over the pages (egui drags them only by touch,
        // RC-PDF-VIEWER-11.3); the scroller sits under the pages so their own controls take the
        // pointer first.
        let scroller = crate::common::drag::primary(ui.interact(
            area,
            id.with("document"),
            Sense::CLICK | Sense::DRAG | Sense::FOCUSABLE,
        ));
        let mut scroll = ScrollArea::both()
            .id_salt(id.with("scroller"))
            .auto_shrink([false, false]);
        if let Some(offset) = offset {
            crate::scroll_region::land_jump(ui);
            scroll = scroll.scroll_offset(offset.max(Vec2::ZERO));
        }
        let pixels_per_point = ui.ctx().pixels_per_point();
        let pages = crate::common::access::Members::of(ui);
        let output = scroll.show_viewport(ui, |ui, viewport| {
            ui.set_min_size(column.size);
            let origin = ui.min_rect().min;
            let near = column.near_pages(viewport);
            for index in near.clone() {
                let Some(page) = column.pages.get(index) else {
                    continue;
                };
                let page = page.translate(origin.to_vec2());
                let region = Self::page_region(ui, id, inner, index, page, column.scale);
                let members = crate::common::access::Members::of(ui);
                Self::draw_page(ui, inner, index, page, pixels_per_point);
                Self::paint_matches(ui, inner, index, page, column.scale);
                Self::paint_selection(ui, inner, index, page, column.scale);
                let at = PdfPageViewport {
                    page: index,
                    rect: page,
                    scale: column.scale,
                };
                Self::page_links(ui, inner, at, out);
                Self::attachment_pins(ui, inner, at);
                self.draw_overlay(ui, at);
                members.join(&region);
                out.page_viewports.push(at);
            }
            let painter = ui.painter();
            for page in slice_part(&column.pages, near.clone()) {
                let page = page.translate(origin.to_vec2());
                painter.rect_stroke(
                    page,
                    0.0,
                    Stroke::new(1.0, theme.border()),
                    StrokeKind::Outside,
                );
            }
            (near, origin)
        });
        pages.join(&scroller);
        let (near, origin) = output.inner;
        // Pages away from the view give back their bitmaps and drawings in flight.
        inner.textures.retain(|page, _| near.contains(page));
        inner
            .requested
            .retain(|key| key.thumbnail || near.contains(&key.page));
        let requested = inner.requested.clone();
        inner.engine.retain(|key| requested.contains(key));
        let viewport = Rect::from_min_size(
            pos2(
                output.state.clamped_offset().x,
                output.state.clamped_offset().y,
            ),
            output.inner_rect.size(),
        );
        inner.view = output.inner_rect.size();
        inner.offset = output.state.clamped_offset();
        inner.column = column;
        if ready {
            let current = inner.column.current_page(viewport);
            if current != inner.current_page {
                inner.current_page = current;
                out.page_changed = Some(current);
            }
            let position = inner.column.position_at(viewport.top());
            if inner.position.is_none_or(|last| {
                last.page != position.page || (last.top - position.top).abs() >= 0.01
            }) {
                inner.position = Some(position);
                out.visible_position = Some(position);
            }
        }
        let near_pages: Vec<usize> = near.clone().collect();
        self.update_search(ui.ctx(), inner, &near_pages, out);
        if ready {
            Self::pointer(inner, &scroller, origin, out);
            self.context_menu(inner, &scroller, origin, out);
        }
        if scroller.clicked() || scroller.drag_started() {
            scroller.request_focus();
        }
        let label = self.label.clone();
        scroller.describe(&|| egui::WidgetInfo::labeled(egui::Role::Document, true, &label));
        accesskit_node(ui.ctx(), scroller.id, &mut |node| {
            if inner_busy(&inner.phase) {
                node.set_busy();
            }
        });
        // RC-FOCUS-1.5: a followed link's page goes out of view, and its link with it.
        let pages = id.with("pages");
        crate::focus::recover(ui, pages, output.inner_rect, Some(scroller.id));
        crate::focus::watch_area(ui, output.inner_rect, pages);
        if focus_visible(&scroller) {
            paint_focus_inset(
                ui.painter(),
                output.inner_rect,
                egui::CornerRadius::default(),
                &theme,
            );
        }
    }

    /// The region assistive technology reads a drawn page in: named by the page, with a label for
    /// each line of its text once the engine has read it (RC-PDF-VIEWER-2.8).
    fn page_region(
        ui: &Ui,
        id: Id,
        inner: &Inner,
        index: usize,
        page: Rect,
        scale: f32,
    ) -> Response {
        let region = ui.interact(page, id.with(("page", index)), Sense::hover());
        let mut read = false;
        accesskit_node(ui.ctx(), region.id, &mut |node| {
            node.set_role(egui::accesskit::Role::Region);
            node.set_label(strings::page_number(index + 1));
            read = true;
        });
        crate::common::access::placed(&region);
        // Without assistive technology there are no nodes, and nothing is read out.
        if read && let Some(text) = inner.texts.get(&index) {
            let members = crate::common::access::Members::of(ui);
            for (at, (line, rect)) in text.lines.iter().enumerate() {
                let place = inner.on_page(index, *rect, page, scale);
                let shown = ui.interact(place, region.id.with(("line", at)), Sense::hover());
                accesskit_node(ui.ctx(), shown.id, &mut |node| {
                    node.set_role(egui::accesskit::Role::Label);
                    node.set_value(text.slice(line.clone()));
                });
                crate::common::access::placed(&shown);
            }
            members.join(&region);
        }
        region
    }

    /// One page: white paper, its bitmap once drawn, its error if drawing failed; asks for a
    /// sharper bitmap when the zoom or the screen changed (RC-PDF-VIEWER-2.1, 2.6).
    fn draw_page(ui: &mut Ui, inner: &mut Inner, index: usize, page: Rect, pixels_per_point: f32) {
        // `.ui-pdf-viewer__page { background: #ffffff }`: a page is white paper in both themes.
        ui.painter().rect_filled(page, 0.0, egui::Color32::WHITE);
        let [width, height] = bitmap_size(ui, page.size(), pixels_per_point);
        let key = RenderKey {
            page: index,
            width,
            height,
            thumbnail: false,
            turns: inner.turns,
        };
        if let Some(shown) = inner.textures.get(&index) {
            ui.painter().image(
                shown.texture.id(),
                page,
                Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
                egui::Color32::WHITE,
            );
            if shown.key == key {
                return;
            }
        }
        if let Some((failed_key, _)) = inner.failed.get(&index) {
            let failed_key = *failed_key;
            let mut child = ui.new_child(
                UiBuilder::new()
                    .id_salt(("page-error", index))
                    // `.ui-pdf-viewer__page-error { padding: 16px }`
                    .max_rect(page.shrink(16.0))
                    .layout(Layout::top_down(Align::Min)),
            );
            let retry = InlineError::new(strings::page_failed(index + 1))
                .retry()
                .show(&mut child)
                .retry;
            if !retry && failed_key == key {
                return;
            }
            inner.failed.remove(&index);
            inner.sidebar.failed.remove(&index);
        }
        if inner.requested.insert(key) {
            inner
                .requested
                .retain(|other| other.thumbnail || other.page != index || *other == key);
            inner.engine.render(ui.ctx(), key);
        }
    }

    /// The reader's keys: zoom shortcuts anywhere in the viewer, the page keys and scrolling in
    /// the focused scroller, and the wheel with Ctrl or Command over the pages
    /// (RC-PDF-VIEWER-3.4, 3.5, 4.6).
    #[expect(
        clippy::wildcard_enum_match_arm,
        reason = "egui's input events: this reads only the ones it names, and egui adds more"
    )]
    fn keys(&mut self, ui: &Ui, id: Id, inner: &mut Inner, levels: &[f64], rect: Rect) {
        if inner.phase != Phase::Open {
            return;
        }
        let ctx = ui.ctx().clone();
        let applied = inner.applied.unwrap_or(100.0);
        if crate::focus::inside(ui, Some(rect)) {
            let step = |up: bool| find_next_zoom_level(levels, applied, up);
            let (zoom, reset) = ctx.input_mut(|input| {
                let command = egui::Modifiers::COMMAND;
                (
                    zoom_key(input, command),
                    input.consume_key(command, Key::Num0),
                )
            });
            if let Some(level) = zoom.and_then(step) {
                self.request_zoom(inner, PdfZoom::Percent(level));
            }
            if reset {
                self.request_zoom(inner, self.default_zoom);
            }
            // Ctrl or Command + F focuses the find box (RC-PDF-VIEWER-5.8).
            if self.find_controls
                && ctx.input_mut(|input| input.consume_key(egui::Modifiers::COMMAND, Key::F))
            {
                inner.find.focus = true;
                ctx.request_repaint();
            }
        }
        let document = id.with("document");
        if ctx.memory(|memory| memory.has_focus(document)) {
            Self::copy_keys(&ctx, inner);
            let count = inner.sizes.len();
            let fits_page = self.zoom_value(inner) == PdfZoom::PageFit;
            let view = inner.view.y;
            let mut scroll = Vec2::ZERO;
            ctx.input_mut(|input| {
                let none = egui::Modifiers::NONE;
                if take_exact(input, none, Key::Home) {
                    inner.target = Some(Target::Page(0));
                } else if take_exact(input, none, Key::End) {
                    inner.target = Some(Target::Page(count.saturating_sub(1)));
                } else if take_exact(input, none, Key::PageDown) {
                    if fits_page {
                        inner.target = Some(Target::Page((inner.current_page + 1).min(count - 1)));
                    } else {
                        scroll.y += view;
                    }
                } else if take_exact(input, none, Key::PageUp) {
                    if fits_page {
                        inner.target = Some(Target::Page(inner.current_page.saturating_sub(1)));
                    } else {
                        scroll.y -= view;
                    }
                } else if take_exact(input, none, Key::Space) {
                    scroll.y += view;
                } else if take_exact(input, egui::Modifiers::SHIFT, Key::Space) {
                    scroll.y -= view;
                } else if take_exact(input, none, Key::ArrowDown) {
                    scroll.y += ARROW_STEP;
                } else if take_exact(input, none, Key::ArrowUp) {
                    scroll.y -= ARROW_STEP;
                } else if take_exact(input, none, Key::ArrowRight) {
                    scroll.x += ARROW_STEP;
                } else if take_exact(input, none, Key::ArrowLeft) {
                    scroll.x -= ARROW_STEP;
                }
            });
            if scroll != Vec2::ZERO {
                let top = (inner.offset.y + scroll.y).max(0.0);
                inner.target = Some(Target::Position(inner.column.position_at(top)));
                inner.nudge_x += scroll.x;
                ctx.request_repaint();
            }
            // Keys over a focused scroller never reach egui's own focus moves.
            ctx.memory_mut(|memory| memory.move_focus(egui::FocusDirection::None));
        }
        let hovered = ctx
            .pointer_hover_pos()
            .map(|pointer| crate::common::layer::in_layer(&ctx, ui.layer_id(), pointer))
            .is_some_and(|pointer| rect.contains(pointer));
        if hovered {
            let mut steps = 0_i32;
            ctx.input_mut(|input| {
                input.events.retain(|event| match event {
                    Event::MouseWheel {
                        unit,
                        delta,
                        modifiers,
                        ..
                    } if modifiers.command => {
                        match unit {
                            MouseWheelUnit::Point => {
                                inner.wheel_travel += delta.y;
                                while inner.wheel_travel.abs() >= NOTCH {
                                    let up = inner.wheel_travel > 0.0;
                                    steps += if up { 1 } else { -1 };
                                    inner.wheel_travel -= NOTCH.copysign(inner.wheel_travel);
                                }
                            }
                            MouseWheelUnit::Line | MouseWheelUnit::Page => {
                                if delta.y != 0.0 {
                                    steps += if delta.y > 0.0 { 1 } else { -1 };
                                }
                            }
                        }
                        false
                    }
                    _ => true,
                });
            });
            let mut level = applied;
            for _ in 0..steps.unsigned_abs() {
                level = find_next_zoom_level(levels, level, steps > 0).unwrap_or(level);
            }
            if steps != 0 && (level - applied).abs() > 1e-9 {
                self.request_zoom(inner, PdfZoom::Percent(level));
            }
        }
        if inner.zoom_requested {
            // The new zoom lays the pages out, and is reported, on the next pass.
            ctx.request_repaint();
        }
    }
}

/// Whether the scroller is busy: the document is still opening (RC-PDF-VIEWER-1.3).
fn inner_busy(phase: &Phase) -> bool {
    *phase == Phase::Loading
}

/// The document's bytes for the host to save, under a file name (`download`, RC-PDF-VIEWER-9.4).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PdfDownload {
    /// The document as the viewer opened it.
    pub bytes: Arc<[u8]>,
    /// The viewer's label with `.pdf`, such as `Report.pdf`.
    pub file_name: String,
}

impl PdfViewer<'_> {
    /// The commands menu: rotating the pages and saving the document (RC-PDF-VIEWER-9.1).
    fn commands(
        &mut self,
        ui: &mut Ui,
        inner: &mut Inner,
        levels: &[f64],
        ready: bool,
        out: &mut Report,
    ) {
        let zoom = self.zoom_value(inner);
        let applied = inner.applied.unwrap_or(100.0);
        let trigger = Button::icon(Glyph::EllipsisVertical, strings::MORE_OPTIONS)
            .variant(Variant::Ghost)
            .size(Size::Sm)
            .enabled(ready);
        let (_, chosen) = crate::DropdownMenu::from_button(trigger)
            .size(Size::Sm)
            .show(ui, |menu| {
                let mut chosen = None;
                if inner.fold.folds_zoom() {
                    for (up, label) in [(true, strings::ZOOM_IN), (false, strings::ZOOM_OUT)] {
                        let level = find_next_zoom_level(levels, applied, up);
                        let step = menu.add(MenuItem::new(label).enabled(level.is_some()));
                        if step.clicked()
                            && let Some(level) = level
                        {
                            chosen = Some(Command::Zoom(PdfZoom::Percent(level)));
                        }
                    }
                    for (fit, label) in [
                        (PdfZoom::PageWidth, strings::FIT_WIDTH),
                        (PdfZoom::PageFit, strings::FIT_PAGE),
                    ] {
                        let row = menu.add(MenuItem::new(label).checked(zoom == fit));
                        if row.clicked() {
                            chosen = Some(Command::Zoom(fit));
                        }
                    }
                    menu.separator();
                }
                if menu.item(strings::ROTATE_CLOCKWISE).clicked() {
                    chosen = Some(Command::Rotate(true));
                }
                if menu.item(strings::ROTATE_COUNTERCLOCKWISE).clicked() {
                    chosen = Some(Command::Rotate(false));
                }
                menu.separator();
                if menu.item(strings::DOWNLOAD).clicked() {
                    chosen = Some(Command::Download);
                }
                chosen
            });
        match chosen.flatten() {
            Some(Command::Zoom(zoom)) => self.request_zoom(inner, zoom),
            Some(Command::Rotate(clockwise)) => {
                inner.turns = inner.turns.turned(clockwise);
                // The thumbnails turn too: the reader's page comes into view again.
                inner.sidebar.followed = None;
                out.rotation_changed = Some(inner.turns.degrees());
                ui.ctx().request_repaint();
            }
            Some(Command::Download) => {
                if let Some(bytes) = inner.source.bytes() {
                    out.download = Some(PdfDownload {
                        bytes: Arc::clone(bytes),
                        file_name: format!("{}.pdf", self.label),
                    });
                }
            }
            None => {}
        }
    }
}

/// A command from the commands menu.
#[derive(Clone, Copy)]
enum Command {
    Zoom(PdfZoom),
    Rotate(bool),
    Download,
}

/// What a pass gathers for the response.
#[derive(Default)]
struct Report {
    page_changed: Option<usize>,
    zoom_changed: Option<(PdfZoom, f64)>,
    error: Option<String>,
    page_error: Option<(usize, String)>,
    visible_position: Option<PdfPosition>,
    query_changed: Option<String>,
    options_changed: Option<PdfSearchOptions>,
    match_changed: Option<usize>,
    selection_changed: bool,
    page_click: Option<PdfPageSpot>,
    menu_action: Option<(String, PdfMenuTarget)>,
    link_followed: Option<PdfLinkTarget>,
    page_viewports: Vec<PdfPageViewport>,
    rotation_changed: Option<u16>,
    download: Option<PdfDownload>,
}

/// A group's start in the toolbar: a 1 px rule and 8 px before its controls
/// (`.ui-pdf-viewer__group { padding-inline-start: 8px; border-inline-start: 1px }`).
fn group_start(ui: &mut Ui) {
    let theme = Theme::of(ui);
    // A rule as tall as the controls: the row scrolls, so it has no height of its own to fill.
    let height = ui.spacing().interact_size.y;
    let (rect, _) = ui.allocate_exact_size(vec2(1.0, height), Sense::hover());
    ui.painter().rect_filled(rect, 0.0, theme.border());
}
