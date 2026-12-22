//! Slides shown one page at a time (`specs/CAROUSEL.md`).

use egui::{
    Color32, CornerRadius, Id, Key, Rect, Response, Role, Sense, Stroke, StrokeKind, Ui, UiBuilder,
    WidgetInfo, pos2, vec2,
};
use rusty_theme::{Size, Theme};

use crate::{
    Button, Glyph,
    common::{focus_visible, paint_focus_halo, paint_focus_inset},
    tooltip::tooltip,
};

/// The rotation interval by default, in seconds (`interval: 5000`).
pub const CAROUSEL_INTERVAL: f64 = 5.0;

/// How the carousel lets the reader pick a slide (RC-CAROUSEL-1.3).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CarouselPagination {
    /// A dot per slide (the default).
    #[default]
    Dots,
    /// A thumbnail per slide, drawn by [`Carousel::thumbnails`].
    Thumbnails,
    /// No pickers.
    None,
}

/// Which slides render their content (RC-CAROUSEL-1.6).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MountSlides {
    /// Every slide, so a hidden slide is ready and sized (the default).
    #[default]
    All,
    /// A slide once it is first shown, kept while it stays.
    Visited,
}

/// Where a slide page starts after a move of `step` slides from `index`, `forward` or back,
/// among `count` slides with `per_page` shown together: the last page starts at
/// `count - per_page`, and `looping` wraps past either end (RC-CAROUSEL-1.2, 1.5).
pub fn carousel_step(
    index: usize,
    forward: bool,
    step: usize,
    count: usize,
    per_page: usize,
    looping: bool,
) -> usize {
    let last = count.saturating_sub(per_page.max(1));
    if count == 0 {
        return 0;
    }
    let index = index.min(last);
    if forward {
        if index >= last {
            if looping { 0 } else { last }
        } else {
            (index + step).min(last)
        }
    } else if index == 0 {
        if looping { last } else { 0 }
    } else {
        index.saturating_sub(step)
    }
}

/// What the carousel reports this frame.
#[derive(Debug)]
pub struct CarouselResponse {
    /// The carousel's area.
    pub response: Response,
    /// The first shown slide, when it changed this frame.
    pub changed: Option<usize>,
    /// Whether the carousel is rotating.
    pub rotating: bool,
}

/// What the carousel keeps between frames.
#[derive(Clone, Debug)]
struct CarouselState {
    index: usize,
    height: f32,
    rotating: Option<bool>,
    shown_at: f64,
    /// Whether rotation was paused last frame.
    paused: bool,
    visited: Vec<bool>,
    focus_slide: Option<usize>,
    swipe: Option<f32>,
    swiping: Swiping,
}

/// Whether the drag under way swipes the slides.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Swiping {
    #[default]
    Undecided,
    Yes,
    No,
}

/// The thumbnail painter of [`Carousel::thumbnails`].
type ThumbnailFn<'a> = Box<dyn Fn(&mut Ui, usize) + 'a>;

/// Slides shown a page at a time, with previous and next buttons, dots or thumbnails, arrow
/// keys, swiping and optional rotation (RC-CAROUSEL).
#[must_use = "show it with `carousel.show(ui, ..)`"]
pub struct Carousel<'a> {
    id_salt: egui::IdSalt,
    label: String,
    count: usize,
    index: Option<&'a mut usize>,
    looping: bool,
    pagination: CarouselPagination,
    thumbnail: Option<ThumbnailFn<'a>>,
    per_page: usize,
    per_move: Option<usize>,
    autoplay: bool,
    interval: f64,
    reduced_motion: bool,
    swiping: bool,
    mount: MountSlides,
}

impl<'a> Carousel<'a> {
    /// A carousel named `label` of `count` slides.
    pub fn new(
        id_salt: impl std::hash::Hash + std::fmt::Debug,
        label: impl Into<String>,
        count: usize,
    ) -> Self {
        Self {
            id_salt: egui::IdSalt::new(id_salt),
            label: label.into(),
            count,
            index: None,
            looping: false,
            pagination: CarouselPagination::Dots,
            thumbnail: None,
            per_page: 1,
            per_move: None,
            autoplay: false,
            interval: CAROUSEL_INTERVAL,
            reduced_motion: false,
            swiping: false,
            mount: MountSlides::All,
        }
    }

    /// Controls the first shown slide (RC-CAROUSEL-1.2).
    pub fn index(mut self, index: &'a mut usize) -> Self {
        self.index = Some(index);
        self
    }

    /// Previous on the first page shows the last, next on the last shows the first.
    pub fn looping(mut self, looping: bool) -> Self {
        self.looping = looping;
        self
    }

    /// Dots (the default), thumbnails or no pickers (RC-CAROUSEL-1.3).
    pub fn pagination(mut self, pagination: CarouselPagination) -> Self {
        self.pagination = pagination;
        self
    }

    /// Draws each slide's thumbnail in a 64 by 36 picker, and picks thumbnails.
    pub fn thumbnails(mut self, thumbnail: impl Fn(&mut Ui, usize) + 'a) -> Self {
        self.thumbnail = Some(Box::new(thumbnail));
        self.pagination = CarouselPagination::Thumbnails;
        self
    }

    /// Slides shown together, side by side (RC-CAROUSEL-1.5).
    pub fn slides_per_page(mut self, count: usize) -> Self {
        self.per_page = count.max(1);
        self
    }

    /// Slides a move advances, `slides_per_page` by default (RC-CAROUSEL-1.5).
    pub fn slides_per_move(mut self, count: usize) -> Self {
        self.per_move = Some(count.max(1));
        self
    }

    /// Shows the next slide every interval, with a button to stop and start it (RC-CAROUSEL-3).
    pub fn autoplay(mut self, autoplay: bool) -> Self {
        self.autoplay = autoplay;
        self
    }

    /// The rotation interval in seconds; values outside the positive range keep 5 seconds.
    pub fn interval(mut self, seconds: f64) -> Self {
        self.interval = if seconds.is_finite() && seconds > 0.0 {
            seconds
        } else {
            CAROUSEL_INTERVAL
        };
        self
    }

    /// The reader prefers reduced motion: rotation starts stopped (RC-CAROUSEL-3.4), as it does
    /// when the egui style's `animation_time` is 0.
    pub fn reduced_motion(mut self, reduced: bool) -> Self {
        self.reduced_motion = reduced;
        self
    }

    /// A drag across the viewport moves a step (RC-CAROUSEL-2.3).
    pub fn swiping(mut self, swiping: bool) -> Self {
        self.swiping = swiping;
        self
    }

    /// Which slides render their content (RC-CAROUSEL-1.6).
    pub fn mount_slides(mut self, mount: MountSlides) -> Self {
        self.mount = mount;
        self
    }

    /// Shows the carousel; `slide` draws the content of the slide it is given.
    #[allow(clippy::too_many_lines)] // controls, viewport, swipe, rotation and pickers in order
    pub fn show(self, ui: &mut Ui, slide: impl FnMut(&mut Ui, usize)) -> CarouselResponse {
        crate::common::upright(ui, |ui| self.show_upright(ui, slide))
    }

    /// [`Self::show`] in a layout that runs down from the top left.
    fn show_upright(
        mut self,
        ui: &mut Ui,
        mut slide: impl FnMut(&mut Ui, usize),
    ) -> CarouselResponse {
        let id = ui.make_persistent_id(self.id_salt);
        let theme = Theme::of(ui);
        let tokens = theme.tokens;
        let now = ui.input(|input| input.time);
        let mut state: CarouselState = ui.data(|data| data.get_temp(id)).unwrap_or(CarouselState {
            index: 0,
            height: 0.0,
            rotating: None,
            shown_at: now,
            paused: false,
            visited: Vec::new(),
            focus_slide: None,
            swipe: None,
            swiping: Swiping::Undecided,
        });
        let count = self.count;
        let per_page = self.per_page.min(count.max(1));
        let per_move = self.per_move.unwrap_or(per_page);
        let last = count.saturating_sub(per_page);
        let mut index = self
            .index
            .as_deref()
            .copied()
            .unwrap_or(state.index)
            .min(last);
        let before = index;
        let several = count > per_page;
        let rotating_wanted = state
            .rotating
            .unwrap_or(!self.reduced_motion && !crate::motion::reduced(ui.ctx()));
        let max_width = 120.0 + 240.0 * per_page as f32; // max-width: calc(120px + 240px * per-page)
        let width = ui.available_width().min(max_width);
        let outer = Rect::from_min_size(ui.cursor().min, vec2(width, 0.0));
        let carousel_rect_last: Rect = ui
            .data(|data| data.get_temp(id.with("rect")))
            .unwrap_or(outer);
        let hovering = ui.rect_contains_pointer(carousel_rect_last)
            && ui.input(|input| input.pointer.is_moving() || input.pointer.has_pointer());
        let rotation_id: Option<Id> = ui.data(|data| data.get_temp(id.with("rotation")));
        let focus_inside = ui.memory(egui::Memory::focused).is_some_and(|focused| {
            Some(focused) != rotation_id
                && ui
                    .ctx()
                    .read_response(focused)
                    .is_some_and(|response| carousel_rect_last.contains(response.rect.center()))
        });
        let rotating = self.autoplay && several && rotating_wanted;
        let paused = hovering || focus_inside;
        if paused || state.paused {
            // Every slide gets a whole interval once rotation resumes.
            state.shown_at = now;
        }
        state.paused = paused;
        let mut changed = false;
        let layout = egui::Layout::top_down(egui::Align::Min);
        let response = ui
            .scope_builder(
                UiBuilder::new()
                    .max_rect(outer.with_max_y(ui.max_rect().max.y))
                    .layout(layout),
                |ui| {
                    ui.set_max_width(width);
                    ui.spacing_mut().item_spacing.y = 8.0; // .ui-carousel gap: 8px
                    // Controls: rotation at the start, previous and next at the end (RC-CAROUSEL-1.2).
                    if several {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 4.0; // .ui-carousel__controls gap: 4px
                            if self.autoplay {
                                let (glyph, label) = if rotating_wanted {
                                    (Glyph::Pause, "Stop automatic slide show")
                                } else {
                                    (Glyph::Play, "Start automatic slide show")
                                };
                                let button = ui.push_id("rotation", |ui| {
                                    ui.add(Button::icon(glyph, label).size(Size::Sm))
                                });
                                let button = tooltip(button.inner, label);
                                if button.clicked() {
                                    state.rotating = Some(!rotating_wanted);
                                    state.shown_at = now;
                                }
                                ui.data_mut(|data| {
                                    data.insert_temp(id.with("rotation"), button.id)
                                });
                            }
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    let next_enabled = self.looping || index < last;
                                    let next = ui.add(
                                        Button::icon(Glyph::ChevronRight, "Next slide")
                                            .size(Size::Sm)
                                            .enabled(next_enabled)
                                            .focusable_when_disabled(true),
                                    );
                                    let previous_enabled = self.looping || index > 0;
                                    let previous = ui.add(
                                        Button::icon(Glyph::ChevronLeft, "Previous slide")
                                            .size(Size::Sm)
                                            .enabled(previous_enabled)
                                            .focusable_when_disabled(true),
                                    );
                                    if tooltip(next, "Next slide").clicked() {
                                        index = carousel_step(
                                            index,
                                            true,
                                            per_move,
                                            count,
                                            per_page,
                                            self.looping,
                                        );
                                    }
                                    if tooltip(previous, "Previous slide").clicked() {
                                        index = carousel_step(
                                            index,
                                            false,
                                            per_move,
                                            count,
                                            per_page,
                                            self.looping,
                                        );
                                    }
                                },
                            );
                        });
                    }
                    // Arrow keys with focus inside (RC-CAROUSEL-2.1).
                    if focus_inside && several {
                        let pressed = |key| {
                            ui.input_mut(|input| input.consume_key(egui::Modifiers::NONE, key))
                        };
                        if pressed(Key::ArrowRight) {
                            index =
                                carousel_step(index, true, per_move, count, per_page, self.looping);
                        } else if pressed(Key::ArrowLeft) {
                            index = carousel_step(
                                index,
                                false,
                                per_move,
                                count,
                                per_page,
                                self.looping,
                            );
                        }
                    }
                    // Rotation (RC-CAROUSEL-3.1, 3.2).
                    if rotating && !paused && now >= state.shown_at + self.interval {
                        index = if index >= last {
                            0
                        } else {
                            carousel_step(index, true, per_move, count, per_page, false)
                        };
                    }
                    // Viewport.
                    let viewport_height = state.height.max(1.0) + 2.0;
                    let (viewport, _) =
                        ui.allocate_exact_size(vec2(width, viewport_height), Sense::hover());
                    let swipe_response = ui.interact(
                        viewport,
                        id.with("swipe"),
                        if self.swiping && several {
                            Sense::CLICK | Sense::DRAG
                        } else {
                            Sense::hover()
                        },
                    );
                    let swipe_response = crate::common::drag::primary(swipe_response);
                    if self.swiping && several {
                        if swipe_response.drag_started() {
                            state.swiping = Swiping::Undecided;
                        }
                        let drag = crate::finger::drag(ui, &swipe_response, [true, false]);
                        let travel =
                            crate::common::drag::travel(&swipe_response).unwrap_or_default();
                        // A drag is a swipe once it went 10 px, mostly across the slides, unless
                        // it started on a control of a slide.
                        if swipe_response.dragged()
                            && state.swiping == Swiping::Undecided
                            && travel.length() >= 10.0
                        {
                            let own = swipe_response.id;
                            let across = crate::finger::main_axis(travel) == 0
                                && drag.is_some()
                                && !crate::finger::pressed_a_control(ui, viewport, own);
                            state.swiping = if across { Swiping::Yes } else { Swiping::No };
                        }
                        if swipe_response.dragged() && state.swiping == Swiping::Yes {
                            state.swipe = Some(travel.x);
                        }
                        if swipe_response.drag_stopped() {
                            let travel = state.swipe.take().unwrap_or(0.0);
                            let threshold = (viewport.width() / 5.0).min(48.0);
                            if travel.abs() >= threshold.max(10.0) {
                                let forward = travel < 0.0;
                                index = carousel_step(
                                    index,
                                    forward,
                                    per_move,
                                    count,
                                    per_page,
                                    self.looping,
                                );
                            }
                        }
                    }
                    let corner = CornerRadius::from(tokens.radius);
                    ui.painter().rect_filled(viewport, corner, theme.surface());
                    let inner = viewport.shrink(1.0);
                    // `column-gap: 1px`; a panel dragged closed leaves less than the gaps.
                    let column =
                        ((inner.width() - (per_page - 1) as f32) / per_page as f32).max(0.0);
                    let offset = state.swipe.unwrap_or(0.0);
                    if state.visited.len() != count {
                        state.visited.resize(count, false);
                    }
                    let mut tallest: f32 = 0.0;
                    let slot_rect = |slot: usize| {
                        Rect::from_min_size(
                            pos2(
                                inner.min.x + slot as f32 * (column + 1.0) + offset,
                                inner.min.y,
                            ),
                            vec2(column, f32::INFINITY),
                        )
                    };
                    for slide_index in 0..count {
                        let shown = slide_index >= index && slide_index < index + per_page;
                        if shown {
                            state.visited[slide_index] = true;
                        }
                        let mounted = self.mount == MountSlides::All || state.visited[slide_index];
                        let slot = if shown { slide_index - index } else { 0 };
                        let rect = slot_rect(slot);
                        let slide_id = id.with(("slide", slide_index));
                        let mut builder = UiBuilder::new()
                            .max_rect(rect)
                            .id_salt(("slide", slide_index));
                        if !shown {
                            builder = builder.invisible();
                        }
                        // A child that takes no room: the viewport already did.
                        let mut child =
                            ui.new_child(builder.layout(egui::Layout::top_down(egui::Align::Min)));
                        child.set_clip_rect(inner.intersect(child.clip_rect()));
                        child.set_width(column);
                        if mounted {
                            slide(&mut child, slide_index);
                        }
                        let used = child.min_rect().height();
                        tallest = tallest.max(used);
                        if shown {
                            let group_rect =
                                Rect::from_min_size(rect.min, vec2(column, state.height.max(1.0)));
                            let sense = if state.focus_slide == Some(slide_index) {
                                Sense::FOCUSABLE
                            } else {
                                Sense::hover()
                            };
                            let group = ui.interact(group_rect, slide_id, sense);
                            crate::common::access::widget_info(&group, &|| {
                                WidgetInfo::labeled(
                                    Role::Group,
                                    true,
                                    format!("{} of {count}", slide_index + 1),
                                )
                            });
                            crate::common::access::accesskit_node(
                                ui.ctx(),
                                group.id,
                                &mut |node| {
                                    node.set_role_description("slide");
                                },
                            );
                            if focus_visible(&group) {
                                paint_focus_inset(
                                    ui.painter(),
                                    group_rect,
                                    CornerRadius::ZERO,
                                    &theme,
                                );
                            }
                            if slot > 0 {
                                ui.painter().vline(
                                    group_rect.min.x - 0.5,
                                    inner.y_range(),
                                    Stroke::new(1.0, theme.border()),
                                );
                            }
                        }
                    }
                    let known = state.height;
                    state.height = tallest.ceil();
                    if (state.height - known).abs() > 0.5 {
                        let reason = "a carousel's height";
                        crate::common::lay_out_again(ui.ctx(), known <= 0.0, reason);
                    }
                    ui.data_mut(|data| data.insert_temp(id.with("viewport"), viewport));
                    ui.painter().rect_stroke(
                        viewport,
                        corner,
                        Stroke::new(1.0, theme.border()),
                        StrokeKind::Inside,
                    );
                    let live = if rotating && !paused {
                        egui::accesskit::Live::Off
                    } else {
                        egui::accesskit::Live::Polite
                    };
                    crate::common::access::accesskit_node(
                        ui.ctx(),
                        swipe_response.id,
                        &mut |node| {
                            node.set_role(Role::Group);
                            node.set_live(live);
                        },
                    );
                    // Pickers (RC-CAROUSEL-1.3).
                    if several && self.pagination != CarouselPagination::None {
                        self.pickers(ui, id, count, per_page, &mut index, &theme);
                    }
                },
            )
            .response;
        // Focus follows a hidden slide (RC-CAROUSEL-2.2).
        if index != before {
            changed = true;
            state.shown_at = now;
            let viewport: Rect = ui
                .data(|data| data.get_temp(id.with("viewport")))
                .unwrap_or(Rect::NOTHING);
            let focus_was_in_slides = ui.memory(egui::Memory::focused).is_some_and(|focused| {
                ui.ctx()
                    .read_response(focused)
                    .is_some_and(|r| viewport.contains(r.rect.center()))
            });
            if focus_was_in_slides {
                state.focus_slide = Some(index);
                ui.memory_mut(|m| m.request_focus(id.with(("slide", index))));
            }
        } else if state
            .focus_slide
            .is_some_and(|slide| !ui.memory(|m| m.has_focus(id.with(("slide", slide)))))
        {
            state.focus_slide = None;
        }
        state.index = index;
        if let Some(target) = self.index.as_deref_mut() {
            *target = index;
        }
        let label = self.label.clone();
        crate::common::access::accesskit_node(ui.ctx(), response.id, &mut |node| {
            node.set_role(Role::Region);
            node.set_label(label.as_str());
            node.set_role_description("carousel");
        });
        if rotating && !paused {
            // One frame when the next page is due.
            crate::common::repaint_after_seconds(ui.ctx(), state.shown_at + self.interval - now);
        }
        ui.data_mut(|data| {
            data.insert_temp(id.with("rect"), response.rect);
            data.insert_temp(id, state);
        });
        CarouselResponse {
            response,
            changed: changed.then_some(index),
            rotating: rotating && !paused,
        }
    }

    fn pickers(
        &self,
        ui: &mut Ui,
        id: Id,
        count: usize,
        per_page: usize,
        index: &mut usize,
        theme: &Theme,
    ) {
        let thumbnails =
            self.pagination == CarouselPagination::Thumbnails && self.thumbnail.is_some();
        let size = if thumbnails {
            vec2(64.0, 36.0)
        } else {
            vec2(10.0, 10.0)
        }; // .ui-carousel__dot 10px
        let gap = 8.0; // .ui-carousel__pagination gap: 8px
        let pickers = count.saturating_sub(per_page) + 1;
        let total = pickers as f32 * size.x + (pickers.saturating_sub(1)) as f32 * gap;
        let (row, _) = ui.allocate_exact_size(vec2(ui.available_width(), size.y), Sense::hover());
        let mut x = row.center().x - total / 2.0;
        let group = ui.interact(row, id.with("pickers"), Sense::hover());
        crate::common::access::widget_info(&group, &|| {
            WidgetInfo::labeled(Role::Group, true, "Choose a slide")
        });
        for picker in 0..pickers {
            let rect = Rect::from_min_size(pos2(x, row.min.y), size);
            x += size.x + gap;
            let response = ui.interact(rect, id.with(("picker", picker)), Sense::click());
            let current = picker == *index;
            crate::common::access::widget_info(&response, &|| {
                WidgetInfo::selected(Role::Button, true, current, format!("Slide {}", picker + 1))
            });
            crate::common::access::accesskit_node(ui.ctx(), response.id, &mut |node| {
                if current {
                    node.set_aria_current(egui::accesskit::AriaCurrent::True);
                }
            });
            if response.clicked() {
                *index = picker;
            }
            let painter = ui.painter();
            if thumbnails {
                let corner = CornerRadius::from(theme.tokens.radius_sm);
                let opacity = if current || response.hovered() {
                    1.0
                } else {
                    0.7
                };
                let mut child = ui.new_child(
                    UiBuilder::new()
                        .max_rect(rect)
                        .layout(egui::Layout::top_down(egui::Align::Min)),
                );
                child.set_clip_rect(rect);
                child.multiply_opacity(opacity);
                if let Some(thumbnail) = &self.thumbnail {
                    thumbnail(&mut child, picker);
                }
                let (stroke, width) = if current {
                    (theme.accent(), 2.0)
                } else {
                    (
                        Theme::mix(Color32::TRANSPARENT, theme.border_strong(), opacity),
                        1.0,
                    )
                };
                ui.painter().rect_stroke(
                    rect,
                    corner,
                    Stroke::new(width, stroke),
                    StrokeKind::Inside,
                );
                if focus_visible(&response) {
                    paint_focus_halo(ui.painter(), rect, corner, theme);
                }
            } else {
                let center = rect.center();
                if current {
                    painter.circle_filled(center, 5.0, theme.accent());
                } else {
                    if response.hovered() {
                        painter.circle_filled(center, 5.0, theme.hover());
                    }
                    painter.circle_stroke(center, 4.5, Stroke::new(1.0, theme.border_strong()));
                }
                if focus_visible(&response) {
                    paint_focus_halo(painter, rect, CornerRadius::same(5), theme);
                }
            }
        }
    }
}
