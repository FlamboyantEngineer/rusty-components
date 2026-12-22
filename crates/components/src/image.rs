//! Image: a picture that owns its request, shows a placeholder while it loads, tries one backup
//! address, and shows a fallback, with an optional retry, once every source failed
//! (RC-IMAGE-1, RC-IMAGE-2).

use egui::load::TexturePoll;
use egui::{
    ImageSource, Rect, Response, Role, Sense, Shape, Stroke, Ui, UiBuilder, Vec2, WidgetInfo, vec2,
};
use rusty_theme::{Size, Theme, Weight};

use crate::button::Button;
use crate::common::galley;

/// Where an image's request stands (RC-IMAGE-1.3).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ImageStatus {
    /// From a new request until the image loads or fails.
    #[default]
    Loading,
    /// The image loaded.
    Loaded,
    /// Every source failed.
    Error,
}

/// What [`Image::show`] reports.
#[derive(Debug)]
pub struct ImageResponse {
    /// The image, placeholder or fallback.
    pub response: Response,
    /// Where the request stands.
    pub status: ImageStatus,
    /// Whether the status changed this frame, or this is the image's first frame.
    pub status_changed: bool,
    /// Whether the reader pressed "Reload image".
    pub retried: bool,
}

/// The least height of the box shown before the picture loads (`min-height: 48px`).
const PLACEHOLDER_HEIGHT: f32 = 48.0;

#[derive(Clone, Copy, Default)]
struct RequestState {
    /// Which sources the request is for; a change starts a new request (RC-IMAGE-2.2).
    key: u64,
    using_backup: bool,
    failed: bool,
    status: Option<ImageStatus>,
    /// The picture was asked for: it came near the view once (RC-IMAGE-1.7).
    asked: bool,
    /// The loaded picture has faded in.
    entered: bool,
}

/// A general-purpose image: the picture once it loads, a placeholder while it loads, a fallback
/// named by `alt` once every source failed (RC-IMAGE-1, RC-IMAGE-2). Pictures load through the
/// egui image loaders the host installed.
#[must_use = "show it with `image.show(ui)`"]
pub struct Image {
    id_salt: egui::IdSalt,
    source: ImageSource<'static>,
    alt: String,
    backup: Option<ImageSource<'static>>,
    size: Option<Vec2>,
    placeholder: Option<String>,
    fallback: Option<String>,
    show_retry: bool,
}

fn uri(source: &ImageSource<'_>) -> Option<String> {
    match source {
        ImageSource::Uri(uri) | ImageSource::Bytes { uri, .. } => Some(uri.to_string()),
        ImageSource::Texture(_) => None,
    }
}

fn blank(source: &ImageSource<'_>) -> bool {
    uri(source).is_some_and(|uri| uri.trim().is_empty())
}

impl Image {
    /// An image of `source`, named by `alt`; an empty `alt` makes it decorative
    /// (RC-IMAGE-1.2). `id_salt` keeps its request apart from other images'.
    pub fn new(
        id_salt: impl std::hash::Hash + std::fmt::Debug,
        source: impl Into<ImageSource<'static>>,
        alt: impl Into<String>,
    ) -> Self {
        Self {
            id_salt: egui::IdSalt::new(id_salt),
            source: source.into(),
            alt: alt.into(),
            backup: None,
            size: None,
            placeholder: None,
            fallback: None,
            show_retry: false,
        }
    }

    /// A backup address, requested once when the source fails or is blank (RC-IMAGE-2.3).
    pub fn fallback_source(mut self, source: impl Into<ImageSource<'static>>) -> Self {
        self.backup = Some(source.into());
        self
    }

    /// The box the image takes before and after it loads, scaled down to the available width
    /// (RC-IMAGE-1.5).
    pub fn size(mut self, size: Vec2) -> Self {
        self.size = Some(size).filter(|size| size.x.is_finite() && size.y.is_finite());
        self
    }

    /// Text shown while the image loads, hidden from assistive technology (RC-IMAGE-1.4).
    pub fn placeholder(mut self, text: impl Into<String>) -> Self {
        self.placeholder = Some(text.into()).filter(|text| !text.is_empty());
        self
    }

    /// Decorative text shown once every source failed (RC-IMAGE-2.4).
    pub fn fallback(mut self, text: impl Into<String>) -> Self {
        self.fallback = Some(text.into()).filter(|text| !text.is_empty());
        self
    }

    /// Offers "Reload image" after a failure (RC-IMAGE-2.5).
    pub fn show_retry(mut self, show: bool) -> Self {
        self.show_retry = show;
        self
    }

    fn key(&self) -> u64 {
        let sources = [uri(&self.source), self.backup.as_ref().and_then(uri)];
        egui::util::hash(&sources)
    }

    /// Draws the image.
    pub fn show(self, ui: &mut Ui) -> ImageResponse {
        let theme = Theme::of(ui);
        let id = ui.make_persistent_id(self.id_salt);
        let key = self.key();
        let mut state: RequestState = ui
            .ctx()
            .data(|data| data.get_temp(id))
            .filter(|state: &RequestState| state.key == key)
            .unwrap_or(RequestState {
                key,
                ..RequestState::default()
            });
        let available = ui.available_width();
        // The reserved box, scaled down to the width (max-width: 100%; height: auto).
        let reserved = self.size.map(|size| {
            let scale = (available / size.x).min(1.0);
            size * scale
        });
        // A picture far from the view is not asked for: its address learns nothing of the reader
        // until they come near it (RC-IMAGE-1.7).
        let clip = ui.clip_rect();
        let place = Rect::from_min_size(
            ui.cursor().min,
            reserved.unwrap_or(vec2(available, PLACEHOLDER_HEIGHT)),
        );
        state.asked |= clip.expand2(clip.size()).intersects(place);
        // Poll the current source; a failure moves to the backup in the same frame.
        let mut ready = None;
        if state.asked && !state.failed {
            loop {
                let source = if state.using_backup {
                    self.backup.clone()
                } else {
                    Some(self.source.clone())
                };
                let Some(source) = source else {
                    state.failed = true;
                    break;
                };
                let poll = if blank(&source) {
                    None
                } else {
                    egui::Image::new(source)
                        .load_for_size(ui.ctx(), reserved.unwrap_or(Vec2::splat(available)))
                        .ok()
                };
                match poll {
                    Some(TexturePoll::Ready { texture }) => {
                        ready = Some(texture);
                        break;
                    }
                    Some(TexturePoll::Pending { .. }) => break,
                    None if !state.using_backup && self.backup.is_some() => {
                        state.using_backup = true;
                    }
                    None => {
                        state.failed = true;
                        break;
                    }
                }
            }
        }
        let status = if ready.is_some() {
            ImageStatus::Loaded
        } else if state.failed {
            ImageStatus::Error
        } else {
            ImageStatus::Loading
        };
        let status_changed = state.status != Some(status);
        state.status = Some(status);
        state.entered &= ready.is_some();
        let decorative = self.alt.trim().is_empty();
        let tokens = theme.tokens;
        let corner = rusty_theme::radius(tokens.radius_sm);
        let mut retried = false;
        let response = ui
            .scope_builder(UiBuilder::new(), |ui| {
                let response = if let Some(texture) = &ready {
                    let natural = texture.size;
                    let size = reserved
                        .unwrap_or_else(|| natural * (available / natural.x.max(1.0)).min(1.0));
                    let (rect, response) = ui.allocate_exact_size(size, Sense::hover());
                    // `.ui-image__img { transition: opacity var(--ref-duration) }`: a loaded
                    // picture fades in once, in view or not (RC-IMAGE-1.6).
                    let shown = if state.entered {
                        1.0
                    } else {
                        crate::motion::enter(
                            ui.ctx(),
                            id.with("img"),
                            tokens.duration,
                            crate::motion::Ease::Smooth,
                        )
                    };
                    state.entered = shown >= 1.0;
                    if ui.is_rect_visible(rect) {
                        egui::Image::new((texture.id, texture.size))
                            .corner_radius(corner)
                            .tint(egui::Color32::WHITE.gamma_multiply(shown))
                            .paint_at(ui, rect);
                    }
                    response
                } else {
                    // .ui-image__placeholder, .ui-image__fallback: the reserved box, else
                    // the full width; at least 48px tall. Their background is the
                    // percentage --ref-tint-subtle, which CSS drops, so none is drawn.
                    let size = reserved.map_or(vec2(available, PLACEHOLDER_HEIGHT), |size| {
                        vec2(size.x, size.y.max(PLACEHOLDER_HEIGHT))
                    });
                    let (rect, response) = ui.allocate_exact_size(size, Sense::hover());
                    let text = if status == ImageStatus::Error {
                        self.fallback.as_deref()
                    } else {
                        self.placeholder.as_deref()
                    };
                    if ui.is_rect_visible(rect) {
                        if status == ImageStatus::Error {
                            paint_dashed_box(ui, rect, theme.border());
                        }
                        if let Some(text) = text {
                            let galley =
                                galley(ui, text, theme.font(tokens.font_size_sm, Weight::Regular));
                            ui.painter().galley(
                                rect.center() - galley.size() / 2.0,
                                galley,
                                theme.muted(),
                            );
                        }
                    }
                    response
                };
                // RC-IMAGE-1.2, RC-IMAGE-2.4: named by alt while loading, loaded or failed; the
                // placeholder and fallback text stay hidden. A decorative image has no node.
                if !decorative {
                    crate::common::access::widget_info(&response, &|| {
                        WidgetInfo::labeled(Role::Image, true, self.alt.trim())
                    });
                }
                if status == ImageStatus::Error && self.show_retry {
                    // .ui-image__retry { margin-top: 6px }
                    ui.add_space(6.0 - ui.spacing().item_spacing.y);
                    let retry = ui.add(Button::new("Reload image").size(Size::Sm));
                    if retry.clicked() {
                        retried = true;
                        for source in [Some(&self.source), self.backup.as_ref()]
                            .into_iter()
                            .flatten()
                        {
                            if let Some(uri) = uri(source) {
                                ui.ctx().forget_image(&uri);
                            }
                        }
                        state = RequestState {
                            key,
                            ..RequestState::default()
                        };
                        ui.ctx().request_repaint();
                    }
                }
                response
            })
            .inner;
        ui.ctx().data_mut(|data| data.insert_temp(id, state));
        ImageResponse {
            response,
            status,
            status_changed,
            retried,
        }
    }
}

/// `border: 1px dashed`.
fn paint_dashed_box(ui: &Ui, rect: Rect, color: egui::Color32) {
    let rect = rect.shrink(0.5);
    let points = [
        rect.left_top(),
        rect.right_top(),
        rect.right_bottom(),
        rect.left_bottom(),
        rect.left_top(),
    ];
    ui.painter().extend(Shape::dashed_line(
        &points,
        Stroke::new(1.0, color),
        3.0,
        3.0,
    ));
}
