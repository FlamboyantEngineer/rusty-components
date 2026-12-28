//! The PDF engine behind the viewer: hayro opens documents and draws pages, on a worker thread
//! natively and one job per frame on the web, where a page cannot leave the UI thread
//! (RC-PDF-VIEWER-1.1, 2.1).

use std::collections::{BTreeSet, HashSet};
use std::sync::{Arc, Mutex, PoisonError};
#[cfg(not(target_arch = "wasm32"))]
use std::sync::{
    atomic::{AtomicUsize, Ordering},
    mpsc::{Receiver, Sender, channel},
};
#[cfg(not(target_arch = "wasm32"))]
use std::time::{Duration, Instant};

#[cfg(not(target_arch = "wasm32"))]
use egui::ViewportId;
use egui::{ColorImage, Context, Vec2, vec2};
use hayro::hayro_interpret::InterpreterSettings;
use hayro::hayro_syntax::object::{ObjectIdentifier, Stream};
use hayro::hayro_syntax::page::A4;
use hayro::hayro_syntax::{DecryptionError, LoadPdfError, Pdf};
use hayro::vello_cpu::color::palette::css::WHITE;
use hayro::{PixmapSettings, RenderCache, RenderSettings};

use super::geometry::Turns;
use super::limits::{asks_too_much, draws_too_many_forms};
use super::navigation::{Navigation, read_navigation};
use super::text::{PageText, read_page_text};

/// The longest side a page may have, in points: far over the 14,400 of the format's own limit.
const MAX_PAGE_SIDE: f32 = 1_000_000.0;

/// Whether the engine works inside the frame, where nothing can give up on a page it is on
/// (RC-PDF-VIEWER-1.9).
const IN_FRAME: bool = cfg!(target_arch = "wasm32");

/// Why a document did not open.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum OpenError {
    /// The document is protected and the password given, if any, does not open it.
    Locked,
    /// The bytes are not a document the engine can read.
    Invalid(String),
}

/// A page to draw at a size in device pixels.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct RenderKey {
    pub page: usize,
    pub width: u32,
    pub height: u32,
    /// A sidebar thumbnail rather than a page in the column.
    pub thumbnail: bool,
    /// The reader's quarter turns, which the bitmap is drawn at.
    pub turns: Turns,
}

/// Work for the engine, tagged with the document lifetime it belongs to.
enum Job {
    Open {
        lifetime: u64,
        bytes: Arc<[u8]>,
        password: Option<String>,
    },
    Render {
        lifetime: u64,
        key: RenderKey,
    },
    Text {
        lifetime: u64,
        page: usize,
    },
    /// The bytes of a file the document carries, from its embedded file stream.
    File {
        lifetime: u64,
        stream: ObjectIdentifier,
    },
}

/// Which work a job is.
#[cfg(not(target_arch = "wasm32"))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Work {
    Open,
    Render(RenderKey),
    Text(usize),
    File(ObjectIdentifier),
}

#[cfg(not(target_arch = "wasm32"))]
impl Work {
    fn of(job: &Job) -> Self {
        match job {
            Job::Open { .. } => Self::Open,
            Job::Render { key, .. } => Self::Render(*key),
            Job::Text { page, .. } => Self::Text(*page),
            Job::File { stream, .. } => Self::File(*stream),
        }
    }

    fn done(done: &Done) -> Self {
        match done {
            Done::Opened { .. } => Self::Open,
            Done::Rendered { key, .. } => Self::Render(*key),
            Done::Text { page, .. } => Self::Text(*page),
            Done::File { stream, .. } => Self::File(*stream),
        }
    }

    fn job(self, open: &Open) -> Job {
        let lifetime = open.lifetime;
        match self {
            Self::Open => Job::Open {
                lifetime,
                bytes: Arc::clone(&open.bytes),
                password: open.password.clone(),
            },
            Self::Render(key) => Job::Render { lifetime, key },
            Self::Text(page) => Job::Text { lifetime, page },
            Self::File(stream) => Job::File { lifetime, stream },
        }
    }

    /// What the work ends as when the engine gives up on it.
    fn failed(self, lifetime: u64) -> Done {
        match self {
            Self::Open => Done::Opened {
                lifetime,
                result: Err(OpenError::Invalid(
                    "the document takes too long to read".to_owned(),
                )),
            },
            Self::Render(key) => Done::Rendered {
                lifetime,
                key,
                missing_maps: BTreeSet::new(),
                result: Err(format!("page {} takes too long to draw", key.page + 1)),
            },
            Self::Text(page) => Done::Text {
                lifetime,
                page,
                result: Err(format!(
                    "the text of page {} takes too long to read",
                    page + 1
                )),
            },
            Self::File(stream) => Done::File {
                lifetime,
                stream,
                result: Err("the file takes too long to read".to_owned()),
            },
        }
    }
}

/// What the engine finished.
pub(crate) enum Done {
    /// A document opened, with each page's size in points as displayed and its links,
    /// destinations and outline, or did not.
    Opened {
        lifetime: u64,
        result: Result<(Vec<Vec2>, Navigation), OpenError>,
    },
    /// A page was drawn, or failed to.
    Rendered {
        lifetime: u64,
        key: RenderKey,
        /// The predefined character maps its fonts name and this build does not have.
        missing_maps: BTreeSet<String>,
        result: Result<ColorImage, String>,
    },
    /// A page's text was read, or could not be.
    Text {
        lifetime: u64,
        page: usize,
        result: Result<Arc<PageText>, String>,
    },
    /// The bytes of a file the document carries were read, or could not be
    /// (RC-PDF-VIEWER-12.1).
    File {
        lifetime: u64,
        stream: ObjectIdentifier,
        result: Result<Arc<[u8]>, String>,
    },
}

/// The drawings still wanted, so the worker skips pages that left the view meanwhile.
#[derive(Default)]
struct Wanted {
    lifetime: u64,
    keys: HashSet<RenderKey>,
}

/// The engine's own state: the open document.
#[derive(Default)]
struct Worker {
    document: Option<(u64, Arc<Pdf>)>,
}

impl Worker {
    fn run(&mut self, job: Job, wanted: &Mutex<Wanted>) -> Option<Done> {
        match job {
            Job::Open {
                lifetime,
                bytes,
                password,
            } => {
                let current = wanted
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .lifetime;
                if current != lifetime {
                    return None;
                }
                self.document = None;
                let result = guard(|| read_document(bytes, password.as_deref()))
                    .unwrap_or_else(|| {
                        Err(OpenError::Invalid(
                            "the document could not be read".to_owned(),
                        ))
                    })
                    .map(|(pdf, sizes, navigation)| {
                        self.document = Some((lifetime, Arc::new(pdf)));
                        (sizes, navigation)
                    });
                Some(Done::Opened { lifetime, result })
            }
            Job::Render { lifetime, key } => {
                {
                    let wanted = wanted.lock().unwrap_or_else(PoisonError::into_inner);
                    if wanted.lifetime != lifetime || !wanted.keys.contains(&key) {
                        return None;
                    }
                }
                let (open_lifetime, pdf) = self.document.as_ref()?;
                if *open_lifetime != lifetime {
                    return None;
                }
                let missing = MissingMaps::default();
                let result = render(pdf, key, &missing);
                Some(Done::Rendered {
                    lifetime,
                    key,
                    missing_maps: std::mem::take(&mut lock(&missing)),
                    result,
                })
            }
            Job::Text { lifetime, page } => {
                let current = wanted
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .lifetime;
                let (open_lifetime, pdf) = self.document.as_ref()?;
                if current != lifetime || *open_lifetime != lifetime {
                    return None;
                }
                let result = read_text(pdf, page).map(Arc::new);
                Some(Done::Text {
                    lifetime,
                    page,
                    result,
                })
            }
            Job::File { lifetime, stream } => {
                let current = wanted
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .lifetime;
                let (open_lifetime, pdf) = self.document.as_ref()?;
                if current != lifetime || *open_lifetime != lifetime {
                    return None;
                }
                Some(Done::File {
                    lifetime,
                    stream,
                    result: read_file(pdf, stream),
                })
            }
        }
    }
}

/// Runs `work` on a document, which may make the engine panic: `None` when it does, so the worker
/// outlives it. The web cannot unwind: there a panic still ends the page.
fn guard<T>(work: impl FnOnce() -> T) -> Option<T> {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(work)).ok()
}

/// Opens a document and reads each page's size and its navigation.
fn read_document(
    bytes: Arc<[u8]>,
    password: Option<&str>,
) -> Result<(Pdf, Vec<Vec2>, Navigation), OpenError> {
    let pdf = open(bytes, password)?;
    if pdf.pages().is_empty() {
        // A file cut short may still open, without its pages.
        return Err(OpenError::Invalid("the document has no pages".to_owned()));
    }
    let sizes = pdf
        .pages()
        .iter()
        .map(|page| {
            let (width, height) = page.render_dimensions();
            page_size(vec2(width, height))
        })
        .collect();
    let navigation = read_navigation(&pdf);
    Ok((pdf, sizes, navigation))
}

/// A page's size in points; a page whose box is no size a page can have shows as A4 (its numbers
/// would overflow where the pages are laid out).
fn page_size(size: Vec2) -> Vec2 {
    let sound = |side: f32| side > 0.0 && side <= MAX_PAGE_SIDE;
    if sound(size.x) && sound(size.y) {
        size
    } else {
        vec2(A4.x1 as f32, A4.y1 as f32)
    }
}

fn open(bytes: Arc<[u8]>, password: Option<&str>) -> Result<Pdf, OpenError> {
    let data = Arc::new(bytes);
    let opened = match password {
        Some(password) => Pdf::new_with_password(data, password),
        None => Pdf::new(data),
    };
    opened.map_err(|error| match error {
        LoadPdfError::Decryption(DecryptionError::PasswordProtected) => OpenError::Locked,
        other @ (LoadPdfError::Decryption(_) | LoadPdfError::Invalid) => {
            OpenError::Invalid(other.to_string())
        }
    })
}

/// The names of the predefined character maps a page asked for in vain.
type MissingMaps = Arc<Mutex<BTreeSet<String>>>;

/// The engine's settings, noting in `missing` each predefined character map this build does not
/// have: all but the identities without the `pdf-cmaps` feature, else only ones no reader has
/// (RC-PDF-VIEWER-2.7).
fn settings(missing: &MissingMaps) -> InterpreterSettings {
    let settings = InterpreterSettings::default();
    let known = Arc::clone(&settings.cmap_resolver);
    let missing = Arc::clone(missing);
    InterpreterSettings {
        cmap_resolver: Arc::new(move |name| {
            let found = known(name);
            if found.is_none() {
                lock(&missing).insert(String::from_utf8_lossy(name.to_bytes()).into_owned());
            }
            found
        }),
        ..settings
    }
}

/// Draws a page on white paper at `key`'s size; a page the engine panics on fails alone.
fn render(pdf: &Pdf, key: RenderKey, missing: &MissingMaps) -> Result<ColorImage, String> {
    let page = pdf
        .pages()
        .get(key.page)
        .ok_or_else(|| format!("the document has no page {}", key.page + 1))?;
    let (width, height) = page.render_dimensions();
    // The page draws unturned at the turned bitmap's size, then turns.
    let (target_width, target_height) = if key.turns.0 % 2 == 1 {
        (key.height, key.width)
    } else {
        (key.width, key.height)
    };
    let draw = || {
        if asks_too_much(page) || IN_FRAME && draws_too_many_forms(page) {
            return None;
        }
        let cache = RenderCache::new();
        Some(hayro::render(
            page,
            &cache,
            &settings(missing),
            &RenderSettings::default(),
            &PixmapSettings {
                x_scale: target_width as f32 / width,
                y_scale: target_height as f32 / height,
                bg_color: WHITE,
            },
        ))
    };
    let pixmap = guard(draw)
        .flatten()
        .ok_or_else(|| format!("page {} could not be drawn", key.page + 1))?;
    let size = [usize::from(pixmap.width()), usize::from(pixmap.height())];
    let image = ColorImage::from_rgba_premultiplied(size, pixmap.data_as_u8_slice());
    Ok(turn_image(image, key.turns))
}

/// The bitmap turned clockwise by `turns` quarter turns (RC-PDF-VIEWER-9.2).
fn turn_image(image: ColorImage, turns: Turns) -> ColorImage {
    let [width, height] = image.resolution();
    if turns.0.is_multiple_of(4) {
        return image;
    }
    let size = if turns.0 % 2 == 1 {
        [height, width]
    } else {
        [width, height]
    };
    let source = image.pixels();
    let mut pixels = Vec::with_capacity(width * height);
    for y in 0..size[1] {
        for x in 0..size[0] {
            // The source pixel each turned pixel shows.
            let (from_x, from_y) = match turns.0 % 4 {
                1 => (y, height - 1 - x),
                2 => (width - 1 - x, height - 1 - y),
                _ => (width - 1 - y, x),
            };
            pixels.push(
                source
                    .get(from_y * width + from_x)
                    .copied()
                    .unwrap_or_default(),
            );
        }
    }
    ColorImage::new(size, pixels)
}

/// Reads a page's text; a page the engine panics on fails alone.
fn read_text(pdf: &Pdf, index: usize) -> Result<PageText, String> {
    let page = pdf
        .pages()
        .get(index)
        .ok_or_else(|| format!("the document has no page {}", index + 1))?;
    guard(|| (!IN_FRAME || !draws_too_many_forms(page)).then(|| read_page_text(page)))
        .flatten()
        .ok_or_else(|| format!("the text of page {} could not be read", index + 1))
}

/// Reads the bytes of an embedded file stream, decrypted and decoded; a stream the engine panics on
/// fails alone (RC-PDF-VIEWER-12.1).
fn read_file(pdf: &Pdf, stream: ObjectIdentifier) -> Result<Arc<[u8]>, String> {
    guard(|| {
        let stream = pdf.xref().get::<Stream<'_>>(stream)?;
        stream.decoded().ok().map(|bytes| Arc::from(bytes.as_ref()))
    })
    .flatten()
    .ok_or_else(|| "the file could not be read".to_owned())
}

/// How long the engine may take over a page before the viewer gives up on it.
#[cfg(not(target_arch = "wasm32"))]
const PAGE_LIMIT: Duration = Duration::from_secs(20);
/// How long it may take to open a document.
#[cfg(not(target_arch = "wasm32"))]
const OPEN_LIMIT: Duration = Duration::from_mins(1);
/// The most threads left behind, still busy with work nobody waits for: no more documents open
/// until one of them is through.
#[cfg(not(target_arch = "wasm32"))]
const MAX_LEFT_BEHIND: usize = 8;
/// The threads left behind now, in the whole process: a thread cannot be stopped from outside.
#[cfg(not(target_arch = "wasm32"))]
static LEFT_BEHIND: AtomicUsize = AtomicUsize::new(0);

/// What a worker is on, and whether its engine left it.
#[cfg(not(target_arch = "wasm32"))]
#[derive(Default)]
struct Status {
    current: Option<(Instant, Work)>,
    left: bool,
}

/// A job, and the window to wake for it.
#[cfg(not(target_arch = "wasm32"))]
struct Asked {
    job: Job,
    ctx: Context,
    /// Apart from the UI thread egui knows no window but the first.
    window: ViewportId,
}

#[cfg(not(target_arch = "wasm32"))]
impl Asked {
    /// `job`, asked for by the window `ctx` draws.
    fn of(ctx: &Context, job: Job) -> Self {
        Self {
            job,
            ctx: ctx.clone(),
            window: ctx.viewport_id(),
        }
    }
}

/// The worker thread: where its jobs go in and its results come out. Dropping it ends the thread
/// and frees the document, at once or when the thread is through with what it is on.
#[cfg(not(target_arch = "wasm32"))]
struct Thread {
    /// Each job brings the context to wake for it. The context holds the viewer, which holds this
    /// sender: a worker that kept the context between jobs would keep all three alive for ever.
    jobs: Sender<Asked>,
    done: Receiver<Done>,
    status: Arc<Mutex<Status>>,
}

#[cfg(not(target_arch = "wasm32"))]
impl Thread {
    /// Starts a worker that wakes the window a job was asked from whenever it takes or finishes
    /// the job.
    fn spawn(wanted: &Arc<Mutex<Wanted>>) -> std::io::Result<Self> {
        if LEFT_BEHIND.load(Ordering::Relaxed) >= MAX_LEFT_BEHIND {
            return Err(std::io::Error::other(
                "too many documents before it are still being read",
            ));
        }
        let (finished, done) = channel();
        let (jobs, incoming) = channel::<Asked>();
        let status = Arc::new(Mutex::new(Status::default()));
        let wanted = Arc::clone(wanted);
        let own = Arc::clone(&status);
        std::thread::Builder::new()
            .name("pdf-viewer".into())
            .spawn(move || {
                let mut worker = Worker::default();
                while let Ok(Asked { job, ctx, window }) = incoming.recv() {
                    lock(&own).current = Some((Instant::now(), Work::of(&job)));
                    // The time limit runs from here: the next poll sees it, and wakes again
                    // when it is over (RC-PDF-VIEWER-1.9).
                    ctx.request_repaint_of(window);
                    let result = worker.run(job, &wanted);
                    let mut status = lock(&own);
                    status.current = None;
                    if status.left {
                        LEFT_BEHIND.fetch_sub(1, Ordering::Relaxed);
                        break;
                    }
                    drop(status);
                    if let Some(result) = result {
                        if finished.send(result).is_err() {
                            break;
                        }
                        ctx.request_repaint_of(window);
                    }
                }
            })?;
        Ok(Self { jobs, done, status })
    }
}

#[cfg(not(target_arch = "wasm32"))]
impl Drop for Thread {
    fn drop(&mut self) {
        let mut status = lock(&self.status);
        if status.current.is_some() {
            status.left = true;
            LEFT_BEHIND.fetch_add(1, Ordering::Relaxed);
        }
    }
}

fn lock<T>(held: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    held.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The document an engine works on, to open it again on another worker.
#[cfg(not(target_arch = "wasm32"))]
struct Open {
    lifetime: u64,
    bytes: Arc<[u8]>,
    password: Option<String>,
}

/// Opens documents and draws pages away from the frame that asked, and hands the results back. It
/// holds a worker only from the first document it opens until it is released, and leaves one that
/// is busy with work nobody waits for or that takes too long (RC-PDF-VIEWER-1.9).
#[derive(Default)]
pub(crate) struct Engine {
    wanted: Arc<Mutex<Wanted>>,
    #[cfg(not(target_arch = "wasm32"))]
    thread: Option<Thread>,
    #[cfg(not(target_arch = "wasm32"))]
    open: Option<Open>,
    /// The work asked for and not answered.
    #[cfg(not(target_arch = "wasm32"))]
    waiting: Vec<Work>,
    /// Answers the engine gives itself, for the next poll.
    #[cfg(not(target_arch = "wasm32"))]
    given_up: Vec<Done>,
    /// The time limits, when they are not the usual ones.
    #[cfg(test)]
    limit: Option<Duration>,
    #[cfg(target_arch = "wasm32")]
    queue: std::collections::VecDeque<Job>,
    #[cfg(target_arch = "wasm32")]
    worker: Worker,
}

impl Engine {
    /// Asks for work on the open document, waking `ctx` when it is done; without one there is nothing to do.
    #[cfg(not(target_arch = "wasm32"))]
    fn submit(&mut self, ctx: &Context, work: Work) {
        let Some(open) = &self.open else {
            return;
        };
        match &self.thread {
            // A worker that hung up answers nothing: the work fails at once.
            Some(thread) if thread.jobs.send(Asked::of(ctx, work.job(open))).is_err() => {
                self.given_up.push(work.failed(open.lifetime));
            }
            Some(_) => self.waiting.push(work),
            // No worker could take over from the last one.
            None => self.given_up.push(work.failed(open.lifetime)),
        }
    }

    /// Starts a new document lifetime and opens `bytes` in it, on a worker that wakes `ctx`:
    /// every job of an earlier lifetime is dropped.
    pub(crate) fn open(
        &mut self,
        ctx: &Context,
        lifetime: u64,
        bytes: Arc<[u8]>,
        password: Option<String>,
    ) {
        self.start(lifetime);
        #[cfg(not(target_arch = "wasm32"))]
        {
            self.waiting.clear();
            self.given_up.clear();
            self.open = Some(Open {
                lifetime,
                bytes,
                password,
            });
            // A worker still on an earlier document would keep this one waiting: another takes it.
            let busy = |thread: &Thread| lock(&thread.status).current.is_some();
            self.thread.take_if(|thread| busy(thread));
            if let Err(error) = self.begin(ctx) {
                self.given_up.push(Done::Opened {
                    lifetime,
                    result: Err(OpenError::Invalid(error.to_string())),
                });
                ctx.request_repaint();
            }
        }
        #[cfg(target_arch = "wasm32")]
        {
            let _ = ctx;
            self.queue.clear();
            self.queue.push_back(Job::Open {
                lifetime,
                bytes,
                password,
            });
        }
    }

    /// Opens the document on the worker, or on a new one when it has none or it died.
    #[cfg(not(target_arch = "wasm32"))]
    fn begin(&mut self, ctx: &Context) -> std::io::Result<()> {
        let Some(open) = &self.open else {
            return Ok(());
        };
        let sent = |thread: &Thread| {
            thread
                .jobs
                .send(Asked::of(ctx, Work::Open.job(open)))
                .is_ok()
        };
        if self.thread.as_ref().is_some_and(sent) {
            return Ok(());
        }
        self.thread = None;
        let thread = Thread::spawn(&self.wanted)?;
        sent(&thread);
        self.thread = Some(thread);
        Ok(())
    }

    /// Gives up on work that takes too long: it fails, and the document opens again on another
    /// worker for the rest.
    #[cfg(not(target_arch = "wasm32"))]
    fn give_up_late_work(&mut self, ctx: &Context) {
        let Some((started, work)) =
            (self.thread.as_ref()).and_then(|thread| lock(&thread.status).current)
        else {
            return;
        };
        let limit = match work {
            Work::Open => OPEN_LIMIT,
            Work::Render(_) | Work::Text(_) | Work::File(_) => PAGE_LIMIT,
        };
        #[cfg(test)]
        let limit = self.limit.unwrap_or(limit);
        let left = limit.saturating_sub(started.elapsed());
        if !left.is_zero() {
            ctx.request_repaint_after(left);
            return;
        }
        self.thread = None;
        let lifetime = self.open.as_ref().map_or(0, |open| open.lifetime);
        self.given_up.push(work.failed(lifetime));
        let waiting = std::mem::take(&mut self.waiting);
        if work != Work::Open {
            // Without another worker (one that cannot start leaves none) the rest fails as it is
            // asked for.
            if self.begin(ctx).is_err() {
                debug_assert!(
                    self.thread.is_none(),
                    "a worker that failed to start is not kept"
                );
            }
            for other in waiting.into_iter().filter(|other| *other != work) {
                self.submit(ctx, other);
            }
        }
        ctx.request_repaint();
    }

    /// Makes `lifetime` the one whose jobs run.
    fn start(&self, lifetime: u64) {
        let mut wanted = lock(&self.wanted);
        wanted.lifetime = lifetime;
        wanted.keys.clear();
    }

    /// Gives back the worker, its document and what it finished; jobs still queued are skipped.
    pub(crate) fn release(&mut self) {
        self.start(u64::MAX);
        *self = Self::default();
    }

    /// Whether it holds a worker.
    #[cfg(test)]
    pub(super) fn is_running(&self) -> bool {
        self.thread.is_some()
    }

    /// Asks for a drawing of a page, waking `ctx` when it is there.
    pub(crate) fn render(&mut self, ctx: &Context, key: RenderKey) {
        lock(&self.wanted).keys.insert(key);
        #[cfg(not(target_arch = "wasm32"))]
        self.submit(ctx, Work::Render(key));
        #[cfg(target_arch = "wasm32")]
        {
            let _ = ctx;
            let lifetime = lock(&self.wanted).lifetime;
            self.queue.push_back(Job::Render { lifetime, key });
        }
    }

    /// Asks for a page's text, waking `ctx` when it is there.
    pub(crate) fn read_text(&mut self, ctx: &Context, page: usize) {
        #[cfg(not(target_arch = "wasm32"))]
        self.submit(ctx, Work::Text(page));
        #[cfg(target_arch = "wasm32")]
        {
            let _ = ctx;
            let lifetime = lock(&self.wanted).lifetime;
            self.queue.push_back(Job::Text { lifetime, page });
        }
    }

    /// Asks for the bytes of a file the document carries, waking `ctx` when they are there.
    pub(crate) fn read_file(&mut self, ctx: &Context, stream: ObjectIdentifier) {
        #[cfg(not(target_arch = "wasm32"))]
        self.submit(ctx, Work::File(stream));
        #[cfg(target_arch = "wasm32")]
        {
            let _ = ctx;
            let lifetime = lock(&self.wanted).lifetime;
            self.queue.push_back(Job::File { lifetime, stream });
        }
    }

    /// Keeps only these drawings wanted: the others are skipped if not yet started.
    #[cfg_attr(
        target_arch = "wasm32",
        expect(
            clippy::needless_pass_by_ref_mut,
            reason = "the native engine drops waiting work too; the web one has none waiting"
        )
    )]
    pub(crate) fn retain(&mut self, keep: impl Fn(&RenderKey) -> bool) {
        #[cfg(not(target_arch = "wasm32"))]
        self.waiting
            .retain(|work| !matches!(work, Work::Render(key) if !keep(key)));
        lock(&self.wanted).keys.retain(keep);
    }

    /// What finished, running queued work where there is no worker thread (the web: one job a
    /// frame).
    pub(crate) fn poll(&mut self, ctx: &Context) -> Vec<Done> {
        #[cfg(target_arch = "wasm32")]
        {
            let mut finished = None;
            while finished.is_none()
                && let Some(job) = self.queue.pop_front()
            {
                finished = self.worker.run(job, &self.wanted);
            }
            if !self.queue.is_empty() {
                ctx.request_repaint();
            }
            finished.into_iter().collect()
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            let finished: Vec<Done> = (self.thread.iter())
                .flat_map(|thread| thread.done.try_iter())
                .collect();
            for done in &finished {
                let work = Work::done(done);
                self.waiting.retain(|waiting| *waiting != work);
            }
            self.give_up_late_work(ctx);
            let mut all = std::mem::take(&mut self.given_up);
            all.extend(finished);
            all
        }
    }
}

#[cfg(test)]
mod tests {

    use super::*;
    use crate::pdf_viewer::wakes::Wakes;

    /// Polls until the engine answers an open.
    fn opened(engine: &mut Engine, ctx: &Context) -> Result<usize, OpenError> {
        answered(engine, ctx, |done| match done {
            Done::Opened { result, .. } => Some(result.map(|(sizes, _)| sizes.len())),
            Done::Rendered { .. } | Done::Text { .. } | Done::File { .. } => None,
        })
    }

    /// Polls until the engine gives the answer `wanted` takes.
    fn answered<T>(engine: &mut Engine, ctx: &Context, wanted: impl Fn(Done) -> Option<T>) -> T {
        let wakes = Wakes::of(ctx);
        loop {
            if let Some(answer) = engine.poll(ctx).into_iter().find_map(&wanted) {
                return answer;
            }
            wakes.next("the engine did not answer");
        }
    }

    // RC-PDF-VIEWER-1.4: work that makes the engine panic fails alone, and a worker that died is
    // replaced by the next document.
    #[test]
    fn rc_pdf_viewer_1_4_a_panic_does_not_end_the_viewer() {
        assert_eq!(guard(|| 7), Some(7));
        assert_eq!(guard(|| -> u8 { std::panic::panic_any(()) }), None);
        let report: Arc<[u8]> =
            Arc::from(include_bytes!("../../../../labs/samples/seasonal-report.pdf").as_slice());
        let ctx = Context::default();
        let mut engine = Engine::default();
        assert!(!engine.is_running());
        // A worker whose thread is gone.
        engine.thread = Some(Thread {
            jobs: channel().0,
            done: channel().1,
            status: Arc::default(),
        });
        engine.open(&ctx, 1, Arc::clone(&report), None);
        assert_eq!(opened(&mut engine, &ctx), Ok(3));
        engine.open(&ctx, 2, Arc::from(b"no document".as_slice()), None);
        assert!(matches!(
            opened(&mut engine, &ctx),
            Err(OpenError::Invalid(_))
        ));
        engine.release();
        assert!(!engine.is_running());
        assert_eq!(engine.poll(&ctx).len(), 0);
    }

    /// A two-page document: the first page's forms draw each other ten times over, `levels`
    /// deep, the second is empty.
    fn form_bomb(levels: usize) -> Arc<[u8]> {
        let page =
            |more: &str| format!("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 100 100] {more} >>");
        let mut objects = vec![
            "<< /Type /Catalog /Pages 2 0 R >>".to_owned(),
            "<< /Type /Pages /Kids [3 0 R 4 0 R] /Count 2 >>".to_owned(),
            page("/Resources << /XObject << /F 6 0 R >> >> /Contents 5 0 R"),
            page(""),
            "<< /Length 5 >>\nstream\n/F Do\nendstream".to_owned(),
        ];
        for level in 0..levels {
            let (inside, content) = if level + 1 == levels {
                (String::new(), "0 0 50 50 re f".to_owned())
            } else {
                (
                    format!("/Resources << /XObject << /F {} 0 R >> >>", level + 7),
                    "/F Do ".repeat(10),
                )
            };
            objects.push(format!(
                "<< /Type /XObject /Subtype /Form /BBox [0 0 100 100] {inside} /Length {} >>\n\
                 stream\n{content}\nendstream",
                content.len()
            ));
        }
        let mut file = "%PDF-1.4\n".to_owned();
        for (index, object) in objects.iter().enumerate() {
            crate::common::append(
                &mut file,
                format_args!("{} 0 obj\n{object}\nendobj\n", index + 1),
            );
        }
        file += "trailer\n<< /Root 1 0 R >>\n%%EOF\n";
        Arc::from(file.into_bytes())
    }

    // RC-PDF-VIEWER-1.9: forms that draw forms are counted without drawing them, so the web can
    // refuse the page.
    #[test]
    fn rc_pdf_viewer_1_9_counts_the_forms_a_page_draws() {
        for (levels, too_many) in [(1, false), (5, false), (7, true), (40, true)] {
            let (pdf, _, _) = read_document(form_bomb(levels), None).expect("a document");
            let refused = draws_too_many_forms(&pdf.pages()[0]);
            assert_eq!(refused, too_many, "{levels} levels");
            assert!(!draws_too_many_forms(&pdf.pages()[1]));
        }
    }

    fn key(page: usize) -> RenderKey {
        RenderKey {
            page,
            width: 100,
            height: 100,
            thumbnail: false,
            turns: Turns::default(),
        }
    }

    // RC-PDF-VIEWER-1.9: a page that takes too long fails alone: the other pages draw on another
    // worker.
    #[test]
    fn rc_pdf_viewer_1_9_gives_up_on_a_page_that_takes_too_long() {
        let ctx = Context::default();
        let mut engine = Engine {
            limit: Some(Duration::from_secs(1)),
            ..Engine::default()
        };
        engine.open(&ctx, 1, form_bomb(8), None);
        assert_eq!(opened(&mut engine, &ctx), Ok(2));
        engine.render(&ctx, key(0));
        engine.render(&ctx, key(1));
        let drawn = |engine: &mut Engine| {
            answered(engine, &ctx, |done| match done {
                Done::Rendered { key, result, .. } => Some((key.page, result.is_ok())),
                Done::Opened { .. } | Done::Text { .. } | Done::File { .. } => None,
            })
        };
        assert_eq!(drawn(&mut engine), (0, false));
        assert_eq!(drawn(&mut engine), (1, true));
    }

    // RC-PDF-VIEWER-1.9: a new document opens at once while the worker is still on a page of the
    // one before.
    #[test]
    fn rc_pdf_viewer_1_9_opens_the_next_document_while_a_page_draws() {
        let ctx = Context::default();
        let mut engine = Engine::default();
        engine.open(&ctx, 1, form_bomb(8), None);
        assert_eq!(opened(&mut engine, &ctx), Ok(2));
        let wakes = Wakes::of(&ctx);
        engine.render(&ctx, key(0));
        let on_the_page = |engine: &Engine| {
            engine.thread.as_ref().is_some_and(|thread| {
                matches!(lock(&thread.status).current, Some((_, Work::Render(_))))
            })
        };
        // The worker wakes the viewer when it takes the page, so the page's time limit is watched
        // even if the viewer looked before that.
        while !on_the_page(&engine) {
            wakes.next("the worker did not take the page");
        }
        engine.open(&ctx, 2, form_bomb(1), None);
        assert_eq!(opened(&mut engine, &ctx), Ok(2));
    }
}
