//! The PDF engine behind the viewer: hayro opens documents and draws pages, on a worker thread
//! natively and one job per frame on the web, where a page cannot leave the UI thread
//! (RC-PDF-VIEWER-1.1, 2.1).

use std::collections::HashSet;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex, PoisonError};

use egui::{ColorImage, Context, Vec2, vec2};
use hayro::hayro_interpret::InterpreterSettings;
use hayro::hayro_syntax::{DecryptionError, LoadPdfError, Pdf};
use hayro::vello_cpu::color::palette::css::WHITE;
use hayro::{PixmapSettings, RenderCache, RenderSettings};

use super::geometry::Turns;
use super::navigation::{Navigation, read_navigation};
use super::text::{PageText, read_page_text};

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
        result: Result<ColorImage, String>,
    },
    /// A page's text was read, or could not be.
    Text {
        lifetime: u64,
        page: usize,
        result: Result<Arc<PageText>, String>,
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
                let result = open(bytes, password.as_deref()).map(|pdf| {
                    let sizes = pdf
                        .pages()
                        .iter()
                        .map(|page| {
                            let (width, height) = page.render_dimensions();
                            vec2(width, height)
                        })
                        .collect();
                    let navigation = read_navigation(&pdf);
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
                let result = render(pdf, key);
                Some(Done::Rendered {
                    lifetime,
                    key,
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
        }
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
        other => OpenError::Invalid(other.to_string()),
    })
}

/// Draws a page on white paper at `key`'s size; a page the engine panics on fails alone.
fn render(pdf: &Pdf, key: RenderKey) -> Result<ColorImage, String> {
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
        let cache = RenderCache::new();
        hayro::render(
            page,
            &cache,
            &InterpreterSettings::default(),
            &RenderSettings::default(),
            &PixmapSettings {
                x_scale: target_width as f32 / width,
                y_scale: target_height as f32 / height,
                bg_color: WHITE,
            },
        )
    };
    #[cfg(not(target_arch = "wasm32"))]
    let pixmap = std::panic::catch_unwind(std::panic::AssertUnwindSafe(draw))
        .map_err(|_| format!("page {} could not be drawn", key.page + 1))?;
    #[cfg(target_arch = "wasm32")]
    let pixmap = draw();
    let size = [usize::from(pixmap.width()), usize::from(pixmap.height())];
    let image = ColorImage::from_rgba_premultiplied(size, pixmap.data_as_u8_slice());
    Ok(turn_image(&image, key.turns))
}

/// The bitmap turned clockwise by `turns` quarter turns (RC-PDF-VIEWER-9.2).
fn turn_image(image: &ColorImage, turns: Turns) -> ColorImage {
    let [width, height] = image.resolution();
    if turns.0.is_multiple_of(4) {
        return image.clone();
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
            pixels.push(source[from_y * width + from_x]);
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
    let read = || read_page_text(page);
    #[cfg(not(target_arch = "wasm32"))]
    let text = std::panic::catch_unwind(std::panic::AssertUnwindSafe(read))
        .map_err(|_| format!("the text of page {} could not be read", index + 1))?;
    #[cfg(target_arch = "wasm32")]
    let text = read();
    Ok(text)
}

/// Opens documents and draws pages away from the frame that asked, and hands the results back.
pub(crate) struct Engine {
    wanted: Arc<Mutex<Wanted>>,
    done: Receiver<Done>,
    #[cfg(not(target_arch = "wasm32"))]
    jobs: Sender<Job>,
    #[cfg(target_arch = "wasm32")]
    queue: std::collections::VecDeque<Job>,
    #[cfg(target_arch = "wasm32")]
    worker: Worker,
    #[cfg(target_arch = "wasm32")]
    finished: Sender<Done>,
}

impl Engine {
    /// An engine that wakes `ctx` whenever it finishes a job.
    pub(crate) fn new(ctx: &Context) -> Self {
        let wanted = Arc::new(Mutex::new(Wanted::default()));
        let (finished, done) = channel();
        #[cfg(not(target_arch = "wasm32"))]
        {
            let (jobs, incoming) = channel::<Job>();
            let ctx = ctx.clone();
            let shared = Arc::clone(&wanted);
            let spawned = std::thread::Builder::new()
                .name("pdf-viewer".into())
                .spawn(move || {
                    let mut worker = Worker::default();
                    while let Ok(job) = incoming.recv() {
                        if let Some(result) = worker.run(job, &shared) {
                            if finished.send(result).is_err() {
                                break;
                            }
                            ctx.request_repaint();
                        }
                    }
                });
            // Without a thread the jobs wait unanswered: the viewer stays loading.
            drop(spawned);
            Self { wanted, done, jobs }
        }
        #[cfg(target_arch = "wasm32")]
        {
            let _ = ctx;
            Self {
                wanted,
                done,
                queue: std::collections::VecDeque::new(),
                worker: Worker::default(),
                finished,
            }
        }
    }

    fn submit(&mut self, job: Job) {
        #[cfg(not(target_arch = "wasm32"))]
        {
            // A closed worker answers nothing; the viewer then keeps waiting, as on a stalled load.
            let _ = self.jobs.send(job);
        }
        #[cfg(target_arch = "wasm32")]
        self.queue.push_back(job);
    }

    /// Starts a new document lifetime and opens `bytes` in it: every job of an earlier lifetime
    /// is dropped.
    pub(crate) fn open(&mut self, lifetime: u64, bytes: Arc<[u8]>, password: Option<String>) {
        {
            let mut wanted = self.wanted.lock().unwrap_or_else(PoisonError::into_inner);
            wanted.lifetime = lifetime;
            wanted.keys.clear();
        }
        #[cfg(target_arch = "wasm32")]
        self.queue.clear();
        self.submit(Job::Open {
            lifetime,
            bytes,
            password,
        });
    }

    /// Ends the current lifetime without opening anything.
    pub(crate) fn close(&mut self, lifetime: u64) {
        let mut wanted = self.wanted.lock().unwrap_or_else(PoisonError::into_inner);
        wanted.lifetime = lifetime;
        wanted.keys.clear();
        #[cfg(target_arch = "wasm32")]
        self.queue.clear();
    }

    /// Asks for a drawing of a page.
    pub(crate) fn render(&mut self, lifetime: u64, key: RenderKey) {
        self.wanted
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .keys
            .insert(key);
        self.submit(Job::Render { lifetime, key });
    }

    /// Asks for a page's text.
    pub(crate) fn read_text(&mut self, lifetime: u64, page: usize) {
        self.submit(Job::Text { lifetime, page });
    }

    /// Keeps only these drawings wanted: the others are skipped if not yet started.
    pub(crate) fn retain(&mut self, keep: impl Fn(&RenderKey) -> bool) {
        self.wanted
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .keys
            .retain(keep);
    }

    /// Runs queued work where there is no worker thread (the web: one job a frame), and returns
    /// what finished.
    pub(crate) fn poll(&mut self, ctx: &Context) -> Vec<Done> {
        #[cfg(target_arch = "wasm32")]
        {
            while let Some(job) = self.queue.pop_front() {
                if let Some(done) = self.worker.run(job, &self.wanted) {
                    let _ = self.finished.send(done);
                    break;
                }
            }
            if !self.queue.is_empty() {
                ctx.request_repaint();
            }
        }
        #[cfg(not(target_arch = "wasm32"))]
        let _ = ctx;
        self.done.try_iter().collect()
    }
}
