//! Skeletons: placeholders in the border color that pulse while content loads
//! (`specs/CONTENT.md`).

use std::f32::consts::TAU;

use egui::{Color32, CornerRadius, Rect, Response, Sense, Ui, UiBuilder, Vec2, vec2};
use rusty_theme::Theme;

/// What a placeholder stands for (`data-shape`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum SkeletonShape {
    /// A block such as media: the container's width, 48 pixels tall. The default.
    #[default]
    Rectangle,
    /// A line of text, at the text's size.
    Text,
    /// A round avatar, 40 pixels across.
    Circle,
}

/// A placeholder block, hidden from assistive technology (RC-SKELETON-1), or, through
/// [`Skeleton::show`], the placeholder over content that is still loading (RC-SKELETON-2).
#[must_use = "add it with `ui.add(skeleton)` or wrap content with `skeleton.show(ui, ..)`"]
#[derive(Clone, Copy, Debug)]
pub struct Skeleton {
    shape: SkeletonShape,
    size: Option<Vec2>,
    animated: bool,
    loading: bool,
}

impl Default for Skeleton {
    fn default() -> Self {
        Self {
            shape: SkeletonShape::default(),
            size: None,
            animated: true,
            loading: true,
        }
    }
}

impl Skeleton {
    /// A rectangle placeholder that pulses.
    pub fn new() -> Self {
        Self::default()
    }

    /// What it stands for.
    pub fn shape(mut self, shape: SkeletonShape) -> Self {
        self.shape = shape;
        self
    }

    /// Its size, in place of the shape's own.
    pub fn size(mut self, size: Vec2) -> Self {
        self.size = Some(size).filter(|size| size.is_finite() && size.min_elem() >= 0.0);
        self
    }

    /// Whether it pulses; `false` is the reduced-motion drawing (RC-SKELETON-1.3).
    pub fn animated(mut self, animated: bool) -> Self {
        self.animated = animated;
        self
    }

    /// Whether the content is still loading, for [`Skeleton::show`]; `true` by default.
    pub fn loading(mut self, loading: bool) -> Self {
        self.loading = loading;
        self
    }

    fn corner(self, theme: &Theme, rect: Rect) -> CornerRadius {
        match self.shape {
            SkeletonShape::Circle => CornerRadius::from(rect.width().min(rect.height()) / 2.0),
            SkeletonShape::Rectangle | SkeletonShape::Text => {
                rusty_theme::radius(theme.tokens.radius_sm)
            }
        }
    }

    /// The placeholder's fill this frame: the border color, pulsing to 45% opacity and back over
    /// `--ref-duration-loop`.
    fn fill(self, ui: &Ui) -> Color32 {
        let theme = Theme::of(ui);
        let color = theme.border();
        if !self.animated || crate::motion::reduced(ui.ctx()) {
            return color;
        }
        let period = theme.tokens.duration_loop.max(0.1);
        let time = ui.input(|input| input.time) as f32;
        ui.ctx().request_repaint();
        // ref-skeleton-pulse: opacity 1 to 0.45 at half way, eased in and out.
        let wave = 0.5 - 0.5 * (TAU * (time % period) / period).cos();
        color.gamma_multiply(1.0 - 0.55 * wave)
    }

    fn paint(self, ui: &Ui, rect: Rect) {
        if ui.is_rect_visible(rect) {
            let theme = Theme::of(ui);
            ui.painter()
                .rect_filled(rect, self.corner(&theme, rect), self.fill(ui));
        }
    }

    /// Shows `content`; while loading, the content keeps its layout but is hidden, takes no input
    /// and is hidden from assistive technology, and the placeholder covers its box
    /// (RC-SKELETON-2, RC-SKELETON-4.1). The content's state is kept when loading ends.
    pub fn show<R>(
        self,
        ui: &mut Ui,
        content: impl FnOnce(&mut Ui) -> R,
    ) -> egui::InnerResponse<R> {
        let loading = self.loading;
        let egui::InnerResponse { inner, response } = ui.scope_builder(UiBuilder::new(), |ui| {
            if loading {
                ui.set_invisible();
                // Busy, and hidden with everything inside it from assistive technology.
                crate::common::access::accesskit_node(ui.ctx(), ui.unique_id(), &mut |node| {
                    node.set_busy();
                    node.set_hidden();
                });
            }
            content(ui)
        });
        if loading {
            self.paint(ui, response.rect);
        }
        egui::InnerResponse::new(inner, response)
    }
}

impl egui::Widget for Skeleton {
    fn ui(self, ui: &mut Ui) -> Response {
        let font_size = Theme::of(ui).tokens.font_size;
        let (size, margin) = match self.shape {
            SkeletonShape::Rectangle => (vec2(ui.available_width(), 48.0), 0.0),
            // height 0.8em, margin-block 0.35em.
            SkeletonShape::Text => (
                vec2(ui.available_width(), 0.8 * font_size),
                0.35 * font_size,
            ),
            SkeletonShape::Circle => (Vec2::splat(40.0), 0.0),
        };
        let size = self.size.unwrap_or(size);
        let (outer, response) =
            ui.allocate_exact_size(size + vec2(0.0, 2.0 * margin), Sense::hover());
        // Placeholders never reach assistive technology.
        crate::common::access::accesskit_node(
            ui.ctx(),
            response.id,
            &mut egui::accesskit::Node::set_hidden,
        );
        self.paint(ui, outer.shrink2(vec2(0.0, margin)));
        response
    }
}

/// Lines of text placeholders, the last of several shortened to 60% (RC-SKELETON-3).
#[must_use = "add it with `ui.add(skeleton_text)`"]
#[derive(Clone, Copy, Debug)]
pub struct SkeletonText {
    lines: usize,
    animated: bool,
}

impl Default for SkeletonText {
    fn default() -> Self {
        Self {
            lines: 3,
            animated: true,
        }
    }
}

impl SkeletonText {
    /// `lines` lines, at least one.
    pub fn new(lines: usize) -> Self {
        Self {
            lines: lines.max(1),
            ..Self::default()
        }
    }

    /// Whether the lines pulse.
    pub fn animated(mut self, animated: bool) -> Self {
        self.animated = animated;
        self
    }
}

impl egui::Widget for SkeletonText {
    fn ui(self, ui: &mut Ui) -> Response {
        let width = ui.available_width();
        ui.scope_builder(UiBuilder::new(), |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            for line in 0..self.lines {
                let last = line + 1 == self.lines && self.lines > 1;
                let line_width = if last { width * 0.6 } else { width };
                let font_size = Theme::of(ui).tokens.font_size;
                ui.add(
                    Skeleton::new()
                        .shape(SkeletonShape::Text)
                        .size(vec2(line_width, 0.8 * font_size))
                        .animated(self.animated),
                );
            }
        })
        .response
    }
}
