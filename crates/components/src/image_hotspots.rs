//! Image Hotspots: an image the reader zooms and scrolls, with rectangular hotspot buttons placed in
//! percent of its natural size, so they stay on their parts of the image at every zoom and viewport
//! size (RC-IMAGE-HOTSPOTS-1). The caller owns every pressed, disabled and advisory state.

use crate::common::access;
use egui::accesskit::{Live, Role as AkRole, Toggled};
use egui::load::TexturePoll;
use egui::{
    Align2, Color32, Rect, Response, Role, Sense, Stroke, StrokeKind, Ui, Vec2, WidgetInfo, pos2,
    vec2,
};
use rusty_theme::{Theme, Weight};

use crate::common::{Tone, focus_visible, live_region, paint_focus_halo, zoom_or_fit};
use crate::image::ImageStatus;
use crate::layout::size_or;
use crate::strings;
use crate::theme::radius;
use crate::zoom_control::{DEFAULT_ZOOM_LEVELS, ZoomControl};
use crate::zoom_view::{self, ZoomView};

/// `.ui-image-hotspots__viewport { height: 320px }`.
const HEIGHT: f32 = 320.0;

/// A hotspot's rectangle in percent of the image's natural width and height, from its top left.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct HotspotRect {
    /// From the image's left edge.
    pub x: f32,
    /// From the image's top edge.
    pub y: f32,
    /// Across the image.
    pub width: f32,
    /// Down the image.
    pub height: f32,
}

impl HotspotRect {
    /// The rectangle kept on the image: its corner inside it, its size up to the image's far edge,
    /// and a non-finite value counted as 0 (RC-IMAGE-HOTSPOTS-1.3).
    #[must_use]
    pub fn clamped(self) -> Self {
        let clamp = |value: f32, max: f32| {
            if value.is_finite() {
                value.clamp(0.0, max)
            } else {
                0.0
            }
        };
        let x = clamp(self.x, 100.0);
        let y = clamp(self.y, 100.0);
        Self {
            x,
            y,
            width: clamp(self.width, 100.0 - x),
            height: clamp(self.height, 100.0 - y),
        }
    }

    /// The rectangle on `canvas`.
    fn on(self, canvas: Rect) -> Rect {
        let at = |x: f32, y: f32| {
            pos2(
                canvas.min.x + canvas.width() * x / 100.0,
                canvas.min.y + canvas.height() * y / 100.0,
            )
        };
        Rect::from_min_max(
            at(self.x, self.y),
            at(self.x + self.width, self.y + self.height),
        )
    }
}

/// One pressable area of the image.
#[derive(Clone, Debug, PartialEq)]
pub struct Hotspot {
    /// Stable key, unique among the hotspots, reported when the hotspot is pressed.
    pub id: String,
    /// The hotspot's accessible name.
    pub label: String,
    /// Where the hotspot covers the image.
    pub rect: HotspotRect,
    /// Pressed state of a toggle hotspot; `None` makes a plain button.
    pub pressed: Option<bool>,
    /// Refuses presses; the hotspot stays focusable so its message can be read.
    pub disabled: bool,
    /// Advisory tone; `None` draws in the accent.
    pub tone: Option<Tone>,
    /// Advisory text under the hotspot, also its description.
    pub message: Option<String>,
}

impl Hotspot {
    /// A hotspot at `x`, `y`, `width` and `height` percent of the image.
    pub fn new(
        id: impl Into<String>,
        label: impl Into<String>,
        [x, y, width, height]: [f32; 4],
    ) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            rect: HotspotRect {
                x,
                y,
                width,
                height,
            },
            pressed: None,
            disabled: false,
            tone: None,
            message: None,
        }
    }

    /// Makes the hotspot a toggle button, pressed or not.
    #[must_use]
    pub fn pressed(mut self, pressed: bool) -> Self {
        self.pressed = Some(pressed);
        self
    }

    /// Refuses presses while staying focusable.
    #[must_use]
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// The advisory tone of the frame and its message.
    #[must_use]
    pub fn tone(mut self, tone: Tone) -> Self {
        self.tone = Some(tone);
        self
    }

    /// Advisory text shown under the hotspot and given as its description.
    #[must_use]
    pub fn message(mut self, message: impl Into<String>) -> Self {
        self.message = Some(message.into());
        self
    }
}

/// What [`ImageHotspots::show`] reports.
#[derive(Debug)]
pub struct ImageHotspotsResponse {
    /// The viewport.
    pub response: Response,
    /// The key of the hotspot pressed this frame.
    pub action: Option<String>,
    /// The image's load status (RC-IMAGE-HOTSPOTS-1.7).
    pub status: ImageStatus,
    /// The zoom the reader asked for this frame, from the zoom control, the keys or the wheel.
    pub zoom_requested: Option<f64>,
}

/// An image with hotspot buttons over a zoomable, scrolling viewport (RC-IMAGE-HOTSPOTS-1).
pub struct ImageHotspots<'a> {
    source: String,
    alt: String,
    natural: Vec2,
    hotspots: &'a [Hotspot],
    label: String,
    zoom: Option<&'a mut f64>,
    show_zoom_reset: bool,
    zooms_on_wheel: bool,
    height: f32,
    id_salt: Option<egui::IdSalt>,
}

impl<'a> ImageHotspots<'a> {
    /// The image at `source`, described by `alt` (empty marks it decorative), whose natural size
    /// in pixels the hotspot percentages refer to.
    pub fn new(
        source: impl Into<String>,
        alt: impl Into<String>,
        natural: Vec2,
        hotspots: &'a [Hotspot],
    ) -> Self {
        Self {
            source: source.into(),
            alt: alt.into(),
            natural,
            hotspots,
            label: String::new(),
            zoom: None,
            show_zoom_reset: false,
            zooms_on_wheel: false,
            height: HEIGHT,
            id_salt: None,
        }
    }

    /// The viewport's accessible name.
    #[must_use]
    pub fn label(mut self, label: impl Into<String>) -> Self {
        self.label = label.into();
        self
    }

    /// The zoom in percent of the fitted size, held by the caller; left out, the widget holds it
    /// from 100%.
    #[must_use]
    pub fn zoom(mut self, zoom: &'a mut f64) -> Self {
        self.zoom = Some(zoom);
        self
    }

    /// Adds the zoom control's reset button, which asks for 100%.
    #[must_use]
    pub fn show_zoom_reset(mut self, show: bool) -> Self {
        self.show_zoom_reset = show;
        self
    }

    /// The wheel over the viewport, and a pinch, step the zoom instead of scrolling.
    #[must_use]
    pub fn zooms_on_wheel(mut self, wheel: bool) -> Self {
        self.zooms_on_wheel = wheel;
        self
    }

    /// The viewport's height (320 by default, and where `height` is no finite length).
    #[must_use]
    pub fn height(mut self, height: f32) -> Self {
        self.height = size_or(height, HEIGHT);
        self
    }

    /// Keeps the zoom and scroll position when what comes before the image changes; without a
    /// salt they go by its place.
    #[must_use]
    pub fn id_salt(mut self, salt: impl std::hash::Hash + std::fmt::Debug) -> Self {
        self.id_salt = Some(egui::IdSalt::new(salt));
        self
    }

    /// Shows the zoom control and the viewport.
    pub fn show(self, ui: &mut Ui) -> ImageHotspotsResponse {
        let id = match &self.id_salt {
            Some(salt) => ui.make_persistent_id(("image-hotspots", salt)),
            None => ui.next_auto_id().with("image-hotspots"),
        };
        let zoom_id = id.with("zoom");
        let mut held: f64 = ui.data(|d| d.get_temp(zoom_id)).unwrap_or(100.0);
        let controlled = self.zoom.is_some();
        let owned = match self.zoom {
            Some(zoom) => zoom,
            None => &mut held,
        };
        let mut shown = zoom_or_fit(*owned);
        let zoom = &mut shown;
        let theme = Theme::of(ui);
        let hotspots = self.hotspots;
        let source = self.source.trim();
        let alt = self.alt;
        let natural = self.natural;
        let label = self.label;
        let zooms_on_wheel = self.zooms_on_wheel;
        let height = self.height;
        let reset = self.show_zoom_reset;
        let inner = ui.vertical(|ui| {
            // `.ui-image-hotspots { gap: 8px }`.
            ui.spacing_mut().item_spacing.y = 8.0;
            let mut control = ZoomControl::new(zoom).zooms_on_wheel(false);
            if reset {
                control = control.reset(100.0);
            }
            let mut zoom_requested = control.show(ui).requested;
            let mut action = None;
            let mut status = ImageStatus::Error;
            let focus_within = ui.memory(egui::Memory::focused).is_some_and(|focused| {
                hotspots
                    .iter()
                    .any(|hotspot| hotspot_id(id, hotspot) == focused)
            });
            let view = ZoomView {
                id,
                natural,
                zoom: *zoom,
                levels: &DEFAULT_ZOOM_LEVELS,
                steps_on_wheel: zooms_on_wheel,
                height,
                label: &label,
                border: true,
                zoom_keys: true,
                focus_within,
            }
            .show(ui, |ui, canvas| {
                status = paint_image(ui, id, source, &alt, canvas, &theme);
                for hotspot in hotspots {
                    if hotspot_button(ui, id, hotspot, canvas, &theme) {
                        action = Some(hotspot.id.clone());
                    }
                }
            });
            if let Some(level) = view.requested {
                *zoom = level;
                zoom_requested = Some(level);
            }
            if zoom_requested.is_some() {
                *owned = *zoom;
            }
            ImageHotspotsResponse {
                response: view.response,
                action,
                status,
                zoom_requested,
            }
        });
        if !controlled {
            ui.data_mut(|d| d.insert_temp(zoom_id, held));
        }
        inner.inner
    }
}

/// Draws the image over the canvas, or the failure alert (RC-IMAGE-HOTSPOTS-1.7).
fn paint_image(
    ui: &Ui,
    id: egui::Id,
    source: &str,
    alt: &str,
    canvas: Rect,
    theme: &Theme,
) -> ImageStatus {
    let status = if source.is_empty() {
        ImageStatus::Error
    } else {
        match egui::Image::new(source).load_for_size(ui.ctx(), canvas.size()) {
            Ok(TexturePoll::Ready { texture }) => {
                let image = egui::Image::new((texture.id, texture.size));
                image.paint_at(ui, canvas);
                if !alt.trim().is_empty() {
                    let node = ui.interact(canvas, id.with("image"), Sense::hover());
                    access::widget_info(&node, &|| {
                        WidgetInfo::labeled(Role::Image, true, alt.trim())
                    });
                }
                ImageStatus::Loaded
            }
            Ok(TexturePoll::Pending { .. }) => ImageStatus::Loading,
            Err(_) => ImageStatus::Error,
        }
    };
    if status == ImageStatus::Error {
        let name = if alt.trim().is_empty() {
            source
        } else {
            alt.trim()
        };
        let message = strings::image_load_failed(name);
        let font = theme.font(theme.tokens.font_size_sm, Weight::Regular);
        // `.ui-image-hotspots__error { padding: 16px }`.
        let wrap = (canvas.width() - 32.0).max(40.0);
        let text = ui
            .painter()
            .layout(message.clone(), font, theme.tokens.danger.color(), wrap);
        let at = Align2::CENTER_CENTER.anchor_size(canvas.center(), text.size());
        let node = ui.interact(at, id.with("error"), Sense::hover());
        access::widget_info(&node, &|| WidgetInfo::labeled(Role::Label, true, &message));
        live_region(ui, node.id, AkRole::Alert, Live::Assertive);
        access::accesskit_node(ui.ctx(), node.id, &mut |builder| {
            builder.set_label(message.clone());
        });
        ui.painter().galley(at.min, text, Color32::PLACEHOLDER);
    }
    status
}

fn hotspot_id(id: egui::Id, hotspot: &Hotspot) -> egui::Id {
    id.with(("hotspot", &hotspot.id))
}

/// One hotspot: a frame in its tone over its part of the image, and its message below. Returns
/// whether it was pressed (RC-IMAGE-HOTSPOTS-1.4 to 1.6).
fn hotspot_button(ui: &Ui, id: egui::Id, hotspot: &Hotspot, canvas: Rect, theme: &Theme) -> bool {
    let rect = hotspot.rect.clamped().on(canvas);
    let response =
        crate::common::press::once(ui.interact(rect, hotspot_id(id, hotspot), Sense::click()));
    if response.gained_focus() {
        zoom_view::reveal(ui.ctx(), id, rect.translate(-canvas.min.to_vec2()));
    }
    let enabled = !hotspot.disabled;
    let message = hotspot
        .message
        .as_deref()
        .map(str::trim)
        .filter(|message| !message.is_empty());
    access::widget_info(&response, &|| {
        let mut info = WidgetInfo::labeled(Role::Button, enabled, &hotspot.label);
        info.selected = hotspot.pressed;
        info
    });
    access::accesskit_node(ui.ctx(), response.id, &mut |node| {
        if let Some(pressed) = hotspot.pressed {
            node.set_toggled(if pressed {
                Toggled::True
            } else {
                Toggled::False
            });
        }
        if let Some(message) = message {
            node.set_description(message.to_owned());
        }
    });
    let tone = hotspot
        .tone
        .map_or_else(|| theme.accent(), |tone| tone.color(theme));
    // `.ui-image-hotspots__hotspot`: tone 8% fill, 20% hovered, 40% pressed.
    let fill = if hotspot.pressed == Some(true) {
        0.40
    } else if response.hovered() && enabled {
        0.20
    } else {
        0.08
    };
    let corner = radius(theme.tokens.radius_sm);
    let painter = ui.painter();
    painter.rect_filled(rect, corner, tone.gamma_multiply(fill));
    if hotspot.pressed == Some(true) {
        // `box-shadow: inset 0 0 0 2px var(--ref-canvas)` inside the 2px border.
        painter.rect_stroke(
            rect.shrink(2.0),
            corner,
            Stroke::new(2.0, theme.canvas()),
            StrokeKind::Inside,
        );
    }
    if enabled {
        painter.rect_stroke(rect, corner, Stroke::new(2.0, tone), StrokeKind::Inside);
    } else {
        dashed_border(painter, rect, tone);
    }
    if focus_visible(&response) {
        paint_focus_halo(painter, rect, corner, theme);
    }
    if let Some(message) = message {
        paint_message(ui, rect, message, hotspot.tone, theme);
    }
    enabled && response.clicked()
}

/// `border-style: dashed` for a disabled hotspot.
fn dashed_border(painter: &egui::Painter, rect: Rect, color: Color32) {
    let rect = rect.shrink(1.0);
    let corners = [
        rect.left_top(),
        rect.right_top(),
        rect.right_bottom(),
        rect.left_bottom(),
        rect.left_top(),
    ];
    painter.extend(egui::Shape::dashed_line(
        &corners,
        Stroke::new(2.0, color),
        6.0,
        4.0,
    ));
}

/// The message hanging under its hotspot, in its tone (`.ui-image-hotspots__message`).
fn paint_message(ui: &Ui, rect: Rect, message: &str, tone: Option<Tone>, theme: &Theme) {
    let font = theme.font(theme.tokens.font_size_xs, Weight::Regular);
    let (fill, ink) = tone.map_or_else(
        || (theme.surface(), theme.text()),
        |tone| (tone.fill(theme), tone.on_fill(theme)),
    );
    let text = ui.painter().layout_no_wrap(message.to_owned(), font, ink);
    // `margin-top: 4px; padding: 2px 6px`.
    let at = rect.left_bottom() + vec2(0.0, 4.0);
    let frame = Rect::from_min_size(at, text.size() + vec2(12.0, 4.0));
    let painter = ui.painter();
    painter.rect_filled(frame, radius(theme.tokens.radius_sm), fill);
    painter.galley(at + vec2(6.0, 2.0), text, Color32::PLACEHOLDER);
}
