//! Annotation layer: anchors annotations to parts of the content it wraps, draws each anchor as
//! highlight marks over it and, with a margin, lays out a card per annotation level with its
//! anchor, stacked without overlap (`specs/ANNOTATION-LAYER.md`).

mod margin;
mod stack;

use std::collections::{BTreeSet, HashMap};
use std::ops::Range;

use egui::{Align, Galley, IdSalt, Layout, Pos2, Rect, Response, Sense, Ui, UiBuilder, pos2, vec2};
use rusty_theme::Theme;

use crate::common::layer::{in_layer, on_top};

pub use margin::{
    AnnotationCardState, AnnotationMargin, AnnotationMarkerState, AnnotationPresentation,
};
pub use stack::{CardCrowding, CardInput, CardPlacement, stack_annotation_cards};

/// `.ui-annotation-layer { column-gap: 24px }`.
const COLUMN_GAP: f32 = 24.0;

/// An anchored annotation: where its anchor is drawn, as the owner's rectangles or a named target
/// the content reports (`Annotation`).
#[derive(Clone, Debug, PartialEq)]
pub struct Annotation {
    /// Identifies the annotation.
    pub id: String,
    /// The anchor's rectangles, in points from the top left corner of the layer's content.
    pub rects: Option<Vec<Rect>>,
    /// The target the content reports through [`AnnotationTargets`], when `rects` is unset.
    pub target: Option<String>,
}

impl Annotation {
    /// An annotation anchored by rectangles in the layer's content coordinates.
    pub fn rects(id: impl Into<String>, rects: impl Into<Vec<Rect>>) -> Self {
        Self {
            id: id.into(),
            rects: Some(rects.into()),
            target: None,
        }
    }

    /// An annotation anchored by the boxes the content reports for `target`.
    pub fn target(id: impl Into<String>, target: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            rects: None,
            target: Some(target.into()),
        }
    }

    /// An annotation without an anchor: its card is orphaned.
    pub fn unanchored(id: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            rects: None,
            target: None,
        }
    }
}

/// What one target covers: its visible boxes and the top of all of them.
#[derive(Clone, Debug, Default)]
struct TargetBoxes {
    visible: Vec<Rect>,
    top: Option<f32>,
}

/// Where the content's targets are, reported as the content draws them (the egui reading of
/// UIC-ANNOTATION-LAYER-1.2's measured elements: egui draws every pass, so the boxes are always
/// current, RC-ANNOTATION-LAYER-1.4).
#[derive(Debug)]
pub struct AnnotationTargets {
    origin: Pos2,
    found: HashMap<String, TargetBoxes>,
}

impl AnnotationTargets {
    /// Reports a box of `target`, in screen points as widgets are drawn. Repeat for each line of a
    /// target that wraps. The box is cut to `ui`'s clip rectangle, so a target scrolled or clipped
    /// out of view draws no mark but keeps its top (RC-ANNOTATION-LAYER-1.5).
    pub fn mark(&mut self, ui: &Ui, target: &str, rect: Rect) {
        let local = rect.translate(-self.origin.to_vec2());
        let boxes = self.found.entry(target.to_owned()).or_default();
        boxes.top = Some(boxes.top.map_or(local.top(), |top| top.min(local.top())));
        let shown = rect.intersect(ui.clip_rect());
        if shown.is_positive() {
            boxes.visible.push(shown.translate(-self.origin.to_vec2()));
        }
    }

    /// Reports the characters `chars` of a galley painted at `galley_pos` as `target`, one box per
    /// line they cover, as an inline element's client rects are.
    pub fn mark_text(
        &mut self,
        ui: &Ui,
        target: &str,
        galley_pos: Pos2,
        galley: &Galley,
        chars: Range<usize>,
    ) {
        let mut start = 0;
        for row in &galley.rows {
            let count = row.char_count_including_newline().0;
            let glyphs = row.char_count_excluding_newline().0;
            let from = chars.start.max(start) - start;
            let to = chars.end.min(start + glyphs).saturating_sub(start);
            if from < to {
                let x0 = row.x_offset(egui::epaint::text::CharIndex(from));
                let x1 = row.x_offset(egui::epaint::text::CharIndex(to));
                let rect = Rect::from_min_max(
                    galley_pos + vec2(row.pos.x + x0, row.min_y()),
                    galley_pos + vec2(row.pos.x + x1, row.max_y()),
                );
                self.mark(ui, target, rect);
            }
            start += count;
        }
    }
}

/// An annotation with the rectangles its anchor shows now, and where its anchor starts.
#[derive(Clone, Debug, PartialEq)]
pub struct AnchoredAnnotation {
    /// The annotation.
    pub annotation: Annotation,
    /// The anchor's visible rectangles, in the layer's content coordinates.
    pub rects: Vec<Rect>,
    /// The top of the anchor, `None` when it is gone; a hidden anchor keeps its top.
    pub top: Option<f32>,
}

/// The annotation drawn on top at a point of the layer's content (the last one listed), if any
/// (`findAnnotationAt`).
pub fn find_annotation_at(anchors: &[AnchoredAnnotation], point: Pos2) -> Option<&str> {
    anchors
        .iter()
        .rev()
        .find(|anchor| {
            anchor.rects.iter().any(|rect| {
                point.x >= rect.left()
                    && point.x <= rect.right()
                    && point.y >= rect.top()
                    && point.y <= rect.bottom()
            })
        })
        .map(|anchor| anchor.annotation.id.as_str())
}

/// What the layer keeps between passes.
#[derive(Clone, Debug, Default)]
struct Memory {
    /// The current annotation, while the owner does not hold it.
    current: Option<String>,
    /// Each entry's height last pass.
    heights: HashMap<String, f32>,
    /// The open cards of the icons presentation, while the owner does not hold them.
    open: BTreeSet<String>,
    /// The entry holding focus last pass.
    focus_entry: Option<String>,
    /// The entry holding focus inside it (not on itself or its marker) last pass.
    focus_inside: Option<String>,
    /// The entry a primary press started in.
    pressed_entry: Option<String>,
    /// An entry focus moved into, made current once no press is held.
    pending: Option<String>,
    /// `default_open` has been read.
    open_seeded: bool,
    /// Focus was in the margin, or in a popup opened from it.
    margin_focused: bool,
}

/// What an annotation layer reports.
#[derive(Debug)]
pub struct AnnotationLayerResponse<R> {
    /// The response of the layer as a whole.
    pub response: Response,
    /// What the content returned.
    pub inner: R,
    /// The current annotation after this pass.
    pub current: Option<String>,
    /// The current annotation changed this pass (`onCurrentKeyChange`).
    pub current_changed: bool,
    /// The anchors, in the order of the annotations.
    pub anchors: Vec<AnchoredAnnotation>,
    /// The open cards of the icons presentation changed this pass (`onOpenKeysChange`).
    pub open_changed: bool,
}

/// Draws the anchors of annotations over its content as highlight marks; pressing a mark makes
/// its annotation current (`AnnotationLayer`, RC-ANNOTATION-LAYER-1).
#[must_use = "show it with `.show(ui, |ui, targets| …)`"]
pub struct AnnotationLayer<'a> {
    id_salt: IdSalt,
    annotations: &'a [Annotation],
    current: Option<&'a mut Option<String>>,
    default_current: Option<String>,
}

impl<'a> AnnotationLayer<'a> {
    /// A layer over `annotations`, its state kept under `id_salt`.
    pub fn new(
        id_salt: impl std::hash::Hash + std::fmt::Debug,
        annotations: &'a [Annotation],
    ) -> Self {
        Self {
            id_salt: IdSalt::new(id_salt),
            annotations,
            current: None,
            default_current: None,
        }
    }

    /// The current annotation, held by the owner (`currentKey`); `None` for none.
    pub fn current(mut self, current: &'a mut Option<String>) -> Self {
        self.current = Some(current);
        self
    }

    /// The annotation current at first, while the layer holds it (`defaultCurrentKey`).
    pub fn default_current(mut self, id: impl Into<String>) -> Self {
        self.default_current = Some(id.into());
        self
    }

    /// Shows the content alone, with the marks over it.
    pub fn show<R>(
        self,
        ui: &mut Ui,
        content: impl FnOnce(&mut Ui, &mut AnnotationTargets) -> R,
    ) -> AnnotationLayerResponse<R> {
        self.show_inner(ui, None, content, &mut |_: &mut Ui, _: &Annotation, _| {})
    }

    /// Shows the content with a margin beside it holding a card per annotation, drawn by `card`
    /// (`AnnotationMargin`, RC-ANNOTATION-LAYER-2).
    pub fn show_with_margin<R>(
        self,
        ui: &mut Ui,
        margin: AnnotationMargin<'_>,
        content: impl FnOnce(&mut Ui, &mut AnnotationTargets) -> R,
        mut card: impl FnMut(&mut Ui, &Annotation, AnnotationCardState),
    ) -> AnnotationLayerResponse<R> {
        self.show_inner(ui, Some(margin), content, &mut card)
    }

    fn show_inner<R>(
        self,
        ui: &mut Ui,
        margin: Option<AnnotationMargin<'_>>,
        content: impl FnOnce(&mut Ui, &mut AnnotationTargets) -> R,
        card: &mut dyn FnMut(&mut Ui, &Annotation, AnnotationCardState),
    ) -> AnnotationLayerResponse<R> {
        crate::common::upright(ui, |ui| self.show_inner_upright(ui, margin, content, card))
    }

    /// [`Self::show_inner`] in a layout that runs down from the top left.
    fn show_inner_upright<R>(
        self,
        ui: &mut Ui,
        mut margin: Option<AnnotationMargin<'_>>,
        content: impl FnOnce(&mut Ui, &mut AnnotationTargets) -> R,
        card: &mut dyn FnMut(&mut Ui, &Annotation, AnnotationCardState),
    ) -> AnnotationLayerResponse<R> {
        let theme = Theme::of(ui);
        let id = ui.make_persistent_id(self.id_salt);
        let mut memory: Memory =
            ui.ctx()
                .data(|data| data.get_temp(id))
                .unwrap_or_else(|| Memory {
                    current: self.default_current.clone(),
                    ..Memory::default()
                });
        let owned = self.current.is_none();
        let mut current = match &self.current {
            Some(current) => (**current).clone(),
            None => memory.current.clone(),
        };
        let before = current.clone();

        // The columns: the content, then the margin beside it (`.ui-annotation-layer`).
        let width = ui.available_width();
        let margin_width = margin.as_mut().map_or(0.0, |margin| {
            margin.width(width - COLUMN_GAP, &mut memory, self.annotations.is_empty())
        });
        let gap = if margin_width > 0.0 { COLUMN_GAP } else { 0.0 };
        let top_left = ui.cursor().min;
        let content_width = (width - margin_width - gap).max(0.0);
        let mut targets = AnnotationTargets {
            origin: top_left,
            found: HashMap::new(),
        };
        let content_rect =
            Rect::from_min_size(top_left, vec2(content_width, ui.available_height()));
        let mut content_ui = ui.new_child(
            UiBuilder::new()
                .id_salt("annotation-content")
                .max_rect(content_rect)
                .layout(Layout::top_down(Align::Min)),
        );
        content_ui.set_width(content_width);
        let inner = content(&mut content_ui, &mut targets);
        let content_height = content_ui.min_rect().height();

        let anchors = anchor(self.annotations, &targets);

        // Marks: drawn over the content, hidden from assistive technology (no widget).
        let painter = ui.painter_at(Rect::from_min_size(
            top_left,
            vec2(content_width, content_height),
        ));
        for anchored in &anchors {
            let is_current = current.as_deref() == Some(anchored.annotation.id.as_str());
            let fill = if is_current {
                theme.tokens.highlight_current.color()
            } else {
                theme.tokens.highlight.color()
            };
            for rect in &anchored.rects {
                painter.rect_filled(
                    rect.translate(top_left.to_vec2()),
                    rusty_theme::radius(theme.tokens.radius_xs),
                    fill,
                );
            }
        }

        // Pressing a mark (outside the margin) makes its annotation current.
        let content_area = Rect::from_min_size(top_left, vec2(content_width, content_height));
        let clicked = ui.input(|input| {
            input
                .pointer
                .primary_clicked()
                .then(|| input.pointer.interact_pos())
                .flatten()
        });
        if let Some((at, pos)) = clicked.map(|at| (at, in_layer(ui.ctx(), ui.layer_id(), at)))
            && content_area.contains(pos)
            // Not one scrolled out of the area around the layer.
            && ui.clip_rect().contains(pos)
            && on_top(ui.ctx(), ui.layer_id(), at)
            && let Some(hit) = find_annotation_at(&anchors, pos - top_left.to_vec2())
        {
            current = Some(hit.to_owned());
        }

        let mut height = content_height;
        let mut open_changed = false;
        if let Some(margin) = margin.as_mut().filter(|_| margin_width > 0.0) {
            let left = top_left.x + content_width + gap;
            let outcome = margin.show(
                ui,
                margin::Place {
                    id,
                    origin: pos2(left, top_left.y),
                    width: margin_width,
                    theme: &theme,
                },
                &anchors,
                &mut current,
                &mut memory,
                card,
            );
            height = height.max(outcome.height);
            open_changed = outcome.open_changed;
        }

        let rect = Rect::from_min_size(top_left, vec2(width, height));
        let response = ui.allocate_rect(rect, Sense::hover());
        if owned {
            memory.current.clone_from(&current);
        }
        if let Some(held) = self.current {
            held.clone_from(&current);
        }
        ui.ctx().data_mut(|data| data.insert_temp(id, memory));
        AnnotationLayerResponse {
            response,
            inner,
            current_changed: current != before,
            current,
            anchors,
            open_changed,
        }
    }
}

/// Each annotation with its anchor: the owner's rectangles, or the boxes its target reported.
fn anchor(annotations: &[Annotation], targets: &AnnotationTargets) -> Vec<AnchoredAnnotation> {
    annotations
        .iter()
        .map(|annotation| {
            if let Some(rects) = &annotation.rects {
                // A rectangle without a place anchors nothing.
                let rects: Vec<Rect> = rects.iter().copied().filter(Rect::is_finite).collect();
                let top = rects.iter().map(Rect::top).reduce(f32::min);
                return AnchoredAnnotation {
                    annotation: annotation.clone(),
                    rects,
                    top,
                };
            }
            let boxes = annotation
                .target
                .as_ref()
                .and_then(|target| targets.found.get(target));
            AnchoredAnnotation {
                annotation: annotation.clone(),
                rects: boxes.map(|boxes| boxes.visible.clone()).unwrap_or_default(),
                top: boxes.and_then(|boxes| {
                    boxes
                        .visible
                        .iter()
                        .map(Rect::top)
                        .reduce(f32::min)
                        .or(boxes.top)
                }),
            }
        })
        .collect()
}
