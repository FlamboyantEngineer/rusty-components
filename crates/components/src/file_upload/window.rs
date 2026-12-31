//! The window as a place that takes files: what the page's own places leave, with a message over
//! the page while files are dragged over it (RC-FILE-UPLOAD-5).

use egui::{
    Area, Context, Id, Order, Rect, Role, Sense, Stroke, Vec2,
    accesskit::{self, Live},
    pos2, vec2,
};
use rusty_theme::{Theme, Weight};

use super::paint_border;
use crate::Glyph;
use crate::common::{
    access::info_labeled,
    file_drop::{files_over, hover_taken, take_for_window, window_takes},
    live_region, setters,
};

/// Takes the files dropped anywhere on the window that no other place on the page takes, and says
/// so over the dimmed page while they are dragged over it.
///
/// Show it once in a pass, after the page and its overlays: every [`crate::FileDropZone`],
/// [`crate::FileUpload`] drop zone and composer has the first choice (RC-FILE-UPLOAD-2.9). While
/// one of them would take the files, the page stays as it is.
///
/// ```no_run
/// # fn page(ctx: &egui::Context) {
/// let shown = rusty_components::FileDropOverlay::new("Drop files to open them")
///     .glyph(rusty_components::Glyph::ArrowUpTray)
///     .show(ctx);
/// for file in shown.dropped {
///     println!("{}", file.path().display());
/// }
/// # }
/// ```
#[must_use = "call `show` to take the files"]
#[derive(Clone, Debug)]
pub struct FileDropOverlay {
    message: String,
    description: Option<String>,
    glyph: Option<Glyph>,
    enabled: bool,
}

/// What a [`FileDropOverlay`] reports for a pass.
#[derive(Clone, Debug, Default)]
#[must_use]
pub struct FileDropOverlayResponse {
    /// Files are dragged over the window and would go to it: the overlay shows.
    pub files_hovered: bool,
    /// What was dropped on the window in this pass, files and folders alike and unread, in order;
    /// empty when it went to a place on the page. `OfferedFile::from_dropped` describes one.
    pub dropped: Vec<egui::DroppedFileHandle>,
}

impl FileDropOverlay {
    /// An overlay that says `message`.
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            description: None,
            glyph: None,
            enabled: true,
        }
    }

    setters! {
        /// A muted line under the message, such as the kinds of files it takes.
        description(description: impl Into<String>) = Some(description.into());
        /// A glyph over the message.
        glyph(glyph: Glyph) = Some(glyph);
        /// While off, the window takes no files and nothing shows. On by default.
        enabled(enabled: bool) = enabled;
    }

    /// Takes the pass's drop when it was left for the window, and draws the overlay.
    pub fn show(self, ctx: &Context) -> FileDropOverlayResponse {
        if !self.enabled {
            return FileDropOverlayResponse::default();
        }
        let dropped = ctx.input(|input| input.raw.dropped_files.clone());
        let dropped = if !dropped.is_empty() && take_for_window(ctx) {
            dropped
        } else {
            Vec::new()
        };
        let files_hovered = files_over(ctx) && window_takes(ctx) && !hover_taken(ctx);
        if files_hovered {
            self.draw(ctx);
            // A backend may send nothing more until the drop; the place it goes to may change.
            ctx.request_repaint();
        }
        FileDropOverlayResponse {
            files_hovered,
            dropped,
        }
    }

    fn draw(&self, ctx: &Context) {
        /// How much of the page the canvas color covers.
        const COVER: f32 = 0.85;
        /// The border's distance from the window's edge.
        const INSET: f32 = 8.0;
        /// The space between the glyph, the message and the description, and beside them.
        const GAP: f32 = 8.0;
        let screen = ctx.content_rect();
        Area::new(Id::unique("rusty-components/file-drop-overlay"))
            .order(Order::Foreground)
            // The place under the pointer still decides who takes the files.
            .interactable(false)
            .fixed_pos(screen.min)
            .constrain(false)
            .show(ctx, |ui| {
                let theme = Theme::of(ui);
                let tokens = theme.tokens;
                let response = ui.allocate_rect(screen, Sense::hover());
                let spoken = match &self.description {
                    Some(description) => format!("{}\n{description}", self.message),
                    None => self.message.clone(),
                };
                info_labeled(&response, Role::Status, true, &spoken);
                live_region(ui, response.id, accesskit::Role::Status, Live::Polite);
                ui.painter()
                    .rect_filled(screen, 0.0, theme.canvas().gamma_multiply(COVER));
                paint_border(
                    ui,
                    screen.shrink(INSET),
                    rusty_theme::radius(tokens.radius_lg),
                    Stroke::new(1.0, tokens.success.color()),
                    false,
                );
                let room = (screen.width() - 2.0 * (INSET + GAP)).max(1.0);
                let lines = |text: &str, size: f32, color| {
                    let font = theme.font(size, Weight::Regular);
                    let mut job = egui::text::LayoutJob::simple(text.to_owned(), font, color, room);
                    job.halign = egui::Align::Center;
                    ui.fonts_mut(|fonts| fonts.layout_job(job))
                };
                let message = lines(&self.message, tokens.font_size_xl, theme.text());
                let description = self
                    .description
                    .as_ref()
                    .map(|text| lines(text, tokens.font_size, theme.muted()));
                // As large as the glyph of an empty page: twice a large control's.
                let side = tokens.icon_size_lg * 2.0;
                let height = message.size().y
                    + self.glyph.map_or(0.0, |_| side + GAP)
                    + description
                        .as_ref()
                        .map_or(0.0, |lines| lines.size().y + GAP);
                let center = screen.center().x;
                let mut y = screen.center().y - height / 2.0;
                if let Some(glyph) = self.glyph {
                    let at = Rect::from_min_size(pos2(center - side / 2.0, y), Vec2::splat(side));
                    glyph.paint(ui.painter(), at, theme.muted());
                    y += side + GAP;
                }
                let below = vec2(0.0, message.size().y + GAP);
                ui.painter().galley(pos2(center, y), message, theme.text());
                if let Some(description) = description {
                    ui.painter()
                        .galley(pos2(center, y) + below, description, theme.muted());
                }
            });
    }
}
