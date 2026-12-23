//! Trace: what an agent did, one line per step, with collapsible details (`specs/TRACE.md`).

use egui::{
    Align, Color32, Id, Layout, Margin, Rect, Response, Role, Sense, Stroke, Ui, UiBuilder, Vec2,
    WidgetInfo, vec2,
};
use rusty_theme::{Theme, Weight};

use crate::{
    AnimatedGlyph, Glyph, Spinner, common::focus_visible, common::paint_focus_halo, fit::one_line,
};

/// A step's progress (`data-status`). A line without one is done.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum TraceStatus {
    /// Done: the default, drawn muted.
    #[default]
    Done,
    /// Under way: the title reads in the text color.
    Running,
    /// Waiting: the icon is faded.
    Pending,
    /// Failed: the line reads in the danger tone.
    Error,
}

/// A line's decorative icon.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum TraceIcon {
    /// A built-in glyph.
    Glyph(Glyph),
    /// The library spinner, for a step under way.
    Spinner,
    /// An animated glyph, for a step under way: a running tool call's (RC-GLYPH-3.4).
    Animated(AnimatedGlyph),
    /// The first frame of an animated glyph, for a step that ended (RC-GLYPH-3.5).
    Still(AnimatedGlyph),
}

/// One step: an icon, a title and a description after it, such as its duration
/// (RC-TRACE-1.1).
#[derive(Clone, Debug)]
#[must_use = "add it with `trace.line(line)`"]
pub struct TraceLine {
    title: String,
    /// Names a collapsible step for the state the trace keeps.
    key: Option<egui::IdSalt>,
    description: Option<String>,
    icon: Option<TraceIcon>,
    status: TraceStatus,
    /// A busy indicator after the title, for chat activity.
    trailing: Option<TraceIcon>,
    /// The title shimmers: a brighter band sweeps across it, as work in progress.
    shimmer: bool,
    /// The text size, the trace's own by default.
    font_size: Option<f32>,
}

impl TraceLine {
    /// A line reading `title`.
    pub fn new(title: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            key: None,
            description: None,
            icon: None,
            status: TraceStatus::Done,
            trailing: None,
            shimmer: false,
            font_size: None,
        }
    }

    #[cfg(feature = "conversation")]
    /// A busy indicator after the title (`ui-chat-steps__spinner`).
    pub(crate) fn trailing(mut self, icon: Option<TraceIcon>) -> Self {
        self.trailing = icon;
        self
    }

    #[cfg(feature = "conversation")]
    /// Sweeps a brighter band of color across the title, as work in progress.
    pub(crate) fn shimmer(mut self, shimmer: bool) -> Self {
        self.shimmer = shimmer;
        self
    }

    #[cfg(feature = "conversation")]
    /// Draws the line at `size` rather than the trace's own text size.
    pub(crate) fn font_size(mut self, size: f32) -> Self {
        self.font_size = Some(size);
        self
    }

    /// Names a collapsible step, so the trace keeps whether it is open when steps come or go
    /// before it (RC-TRACE-2.2).
    pub fn key(mut self, key: impl std::hash::Hash + std::fmt::Debug) -> Self {
        self.key = Some(egui::IdSalt::new(key));
        self
    }

    /// A detail after the title, such as `2.1s`.
    pub fn description(mut self, description: impl Into<String>) -> Self {
        self.description = Some(description.into());
        self
    }

    /// A glyph before the title.
    pub fn glyph(mut self, glyph: Glyph) -> Self {
        self.icon = Some(TraceIcon::Glyph(glyph));
        self
    }

    /// The icon before the title.
    pub fn icon(mut self, icon: TraceIcon) -> Self {
        self.icon = Some(icon);
        self
    }

    /// The step's progress.
    pub fn status(mut self, status: TraceStatus) -> Self {
        self.status = status;
        self
    }

    /// The text a reader hears for the line: the title, then the description.
    fn into_name(self) -> String {
        match self.description {
            Some(description) => format!("{} {description}", self.title),
            None => self.title,
        }
    }

    /// Paints the line from `min` in at most `max_width`; returns its size. `hovered` draws it
    /// in the text color, as a hovered trigger does.
    fn paint(&self, ui: &Ui, min: egui::Pos2, max_width: f32, hovered: bool) -> Vec2 {
        let theme = Theme::of(ui);
        let tokens = theme.tokens;
        let font = theme.font(
            self.font_size.unwrap_or(tokens.font_size_md),
            Weight::Regular,
        );
        let base = match self.status {
            TraceStatus::Error => tokens.danger.color(),
            _ if hovered => theme.text(),
            TraceStatus::Done | TraceStatus::Running | TraceStatus::Pending => theme.muted(),
        };
        let title_color = if self.status == TraceStatus::Running {
            theme.text()
        } else {
            base
        };
        // .ui-trace__line { gap: 6px }
        let gap = 6.0;
        let icon_size = tokens.icon_size_md;
        let height = ui.fonts_mut(|fonts| fonts.row_height(&font)).max(icon_size);
        let painter = ui.painter();
        let mut x = min.x;
        if let Some(icon) = self.icon {
            let rect = Rect::from_min_size(
                egui::pos2(x, min.y + (height - icon_size) / 2.0),
                Vec2::splat(icon_size),
            );
            let color = if self.status == TraceStatus::Pending {
                base.gamma_multiply(0.5)
            } else {
                base
            };
            match icon {
                TraceIcon::Glyph(glyph) => glyph.paint(painter, rect, color),
                TraceIcon::Spinner => Spinner::new().size(icon_size).color(color).paint(ui, rect),
                TraceIcon::Animated(glyph) => glyph.paint(ui, rect, color),
                TraceIcon::Still(glyph) => glyph.paint_still(painter, rect, color),
            }
            x += icon_size + gap;
        }
        let description = self
            .description
            .as_ref()
            .map(|text| crate::common::galley(ui, text.as_str(), font.clone()));
        let trailing_size = tokens.icon_size_sm;
        let reserved = description
            .as_ref()
            .map_or(0.0, |galley| galley.size().x + gap)
            + if self.trailing.is_some() {
                trailing_size + gap
            } else {
                0.0
            };
        let (mut title, _) = one_line(
            ui,
            &self.title,
            font,
            title_color,
            (min.x + max_width - x - reserved).max(0.0),
        );
        let text_y = min.y + (height - title.size().y) / 2.0;
        let title_width = title.size().x;
        if self.shimmer {
            let at = egui::pos2(x, text_y);
            shimmer(ui, &mut title, at, theme.muted(), theme.text());
        }
        painter.galley(egui::pos2(x, text_y), title, title_color);
        x += title_width;
        if let Some(icon) = self.trailing {
            x += gap;
            let rect = Rect::from_min_size(
                egui::pos2(x, min.y + (height - trailing_size) / 2.0),
                Vec2::splat(trailing_size),
            );
            match icon {
                TraceIcon::Glyph(glyph) => glyph.paint(painter, rect, base),
                TraceIcon::Spinner => Spinner::new()
                    .size(trailing_size)
                    .color(base)
                    .paint(ui, rect),
                TraceIcon::Animated(glyph) => glyph.paint(ui, rect, base),
                TraceIcon::Still(glyph) => glyph.paint_still(painter, rect, base),
            }
            x += trailing_size;
        }
        if let Some(description) = description {
            x += gap;
            let width = description.size().x;
            painter.galley(egui::pos2(x, text_y), description, base);
            x += width;
        }
        vec2(x - min.x, height)
    }
}

/// Recolors `galley` as a band of `bright` sweeping across `muted` text, from the start to the end
/// once every two loop durations (`ref-chat-status-shimmer`), and keeps the frames coming while the
/// text, painted at `at`, is in view (RC-MOTION-1.2).
pub(crate) fn shimmer(
    ui: &Ui,
    galley: &mut std::sync::Arc<egui::Galley>,
    at: egui::Pos2,
    muted: Color32,
    bright: Color32,
) {
    if crate::motion::reduced(ui.ctx()) {
        // Reduced motion: no band crosses the text (RC-MOTION-1.3).
        return;
    }
    if !ui.is_rect_visible(galley.rect.translate(at.to_vec2())) {
        return;
    }
    let tokens = Theme::of(ui).tokens;
    let period = f64::from(tokens.duration_loop * 2.0);
    let time = ui.input(|input| input.time);
    ui.ctx().request_repaint();
    let width = galley.size().x.max(1.0);
    // background: linear-gradient(muted 35%, text 50%, muted 65%) 0 0 / 300% 100%, its position
    // moving from 100% to 0: the band's centre (1.5 widths into the gradient, 0.45 wide on each
    // side) crosses from half a width before the start to half a width past the end.
    #[expect(clippy::cast_possible_truncation, reason = "a fraction of one period")]
    let progress = ((time % period) / period) as f32;
    let centre = width * (2.0f32.mul_add(progress, -0.5));
    let half = width * 0.45;
    let galley = std::sync::Arc::make_mut(galley);
    for placed in &mut galley.rows {
        let x0 = placed.pos.x;
        let row = std::sync::Arc::make_mut(&mut placed.row);
        for vertex in &mut row.visuals.mesh.vertices {
            let distance = ((vertex.pos.x + x0) - centre).abs();
            let t = (1.0 - distance / half).clamp(0.0, 1.0);
            vertex.color = muted.lerp_to_gamma(bright, t);
        }
    }
}

/// The steps of a trace, in order (RC-TRACE-1.1). The parts are presentation only: what a step
/// is and when it runs belong to the caller.
///
/// ```no_run
/// # egui::__run_test_ui(|ui| {
/// use rusty_components::{Glyph, Trace, TraceLine};
/// Trace::new().show(ui, |trace| {
///     trace.line(TraceLine::new("Read notes.txt").glyph(Glyph::Document).description("0.2s"));
///     trace.collapsible(TraceLine::new("Thought for 3s").glyph(Glyph::Sparkles), |ui| {
///         ui.label("Compared both lists first.");
///     });
/// });
/// # });
/// ```
#[derive(Clone, Copy, Debug, Default)]
#[must_use = "show it with `.show(ui, |trace| …)`"]
pub struct Trace {}

impl Trace {
    /// An empty trace.
    pub fn new() -> Self {
        Self {}
    }

    /// Lays the steps `content` adds out in a column 6 px apart.
    pub fn show<R>(self, ui: &mut Ui, content: impl FnOnce(&mut TraceUi<'_>) -> R) -> R {
        crate::common::upright(ui, |ui| Self::show_upright(ui, content))
    }

    /// [`Self::show`] in a layout that runs down from the top left.
    fn show_upright<R>(ui: &mut Ui, content: impl FnOnce(&mut TraceUi<'_>) -> R) -> R {
        ui.with_layout(Layout::top_down(Align::Min), |ui| {
            // .ui-trace { gap: 6px }
            ui.spacing_mut().item_spacing.y = 6.0;
            content(&mut TraceUi {
                ui,
                collapsibles: 0,
            })
        })
        .inner
    }
}

/// Adds the steps of a [`Trace`].
pub struct TraceUi<'u> {
    ui: &'u mut Ui,
    /// The collapsible steps added so far.
    collapsibles: usize,
}

/// What a collapsible step did this frame.
#[derive(Debug)]
pub struct TraceCollapsibleResponse<R> {
    /// The trigger button.
    pub trigger: Response,
    /// Whether the details are shown.
    pub expanded: bool,
    /// What the details returned, while shown.
    pub inner: Option<R>,
}

impl TraceUi<'_> {
    /// The trace's ui, for content between steps.
    pub fn ui(&mut self) -> &mut Ui {
        self.ui
    }

    /// Adds a line (RC-TRACE-1.1): text, not a control.
    pub fn line(&mut self, line: TraceLine) -> Response {
        let ui = &mut *self.ui;
        let max = ui.available_width();
        let size = line.paint(ui, ui.cursor().min, max, false);
        let (_, response) = ui.allocate_exact_size(size, Sense::hover());
        let name = line.into_name();
        crate::common::access::widget_info(&response, &|| {
            WidgetInfo::labeled(Role::Label, true, &name)
        });
        response
    }

    /// Adds a step whose details `content` draws while expanded, collapsed at first; the trace
    /// keeps whether it is open (RC-TRACE-2.1), by the step's place among the collapsible steps or
    /// by its [`TraceLine::key`] (RC-TRACE-2.2).
    pub fn collapsible<R>(
        &mut self,
        line: TraceLine,
        content: impl FnOnce(&mut Ui) -> R,
    ) -> TraceCollapsibleResponse<R> {
        // Titles repeat and change as a step ends, so they say nothing about which step it is.
        let id = match line.key {
            Some(key) => self.ui.make_persistent_id(("trace-collapsible", key)),
            None => self
                .ui
                .make_persistent_id(("trace-collapsible", self.collapsibles)),
        };
        self.collapsibles += 1;
        let mut expanded = self.ui.data(|data| data.get_temp(id)).unwrap_or(false);
        let response = self.collapsible_with(line, &mut expanded, content);
        self.ui.data_mut(|data| data.insert_temp(id, expanded));
        response
    }

    /// [`TraceUi::collapsible`] with the expanded state held by the caller.
    pub fn collapsible_with<R>(
        &mut self,
        line: TraceLine,
        expanded: &mut bool,
        content: impl FnOnce(&mut Ui) -> R,
    ) -> TraceCollapsibleResponse<R> {
        let ui = &mut *self.ui;
        let theme = Theme::of(ui);
        let tokens = theme.tokens;
        // .ui-trace__collapsible-trigger { padding: 2px 4px; margin-inline-start: -4px }
        let pad = vec2(4.0, 2.0);
        let indicator = tokens.icon_size_sm;
        let origin = ui.cursor().min - vec2(pad.x, 0.0);
        let id = ui.next_auto_id().with("trace-trigger");
        // Lay out once to size the trigger, then paint with its hover state.
        let probe = {
            let measure = ui.new_child(UiBuilder::new().invisible().sizing_pass());
            line.paint(
                &measure,
                origin + pad,
                ui.available_width() - indicator - 12.0,
                false,
            )
        };
        let size = probe + vec2(4.0 + indicator, 0.0) + pad * 2.0;
        let rect = Rect::from_min_size(origin, size);
        let trigger = crate::common::press::once(ui.interact(rect, id, Sense::click()));
        let hot = trigger.hovered();
        let painted = line.paint(ui, origin + pad, ui.available_width(), hot);
        let indicator_rect = Rect::from_center_size(
            egui::pos2(
                origin.x + pad.x + painted.x + 4.0 + indicator / 2.0,
                rect.center().y,
            ),
            Vec2::splat(indicator),
        );
        let color = if hot { theme.text() } else { theme.muted() };
        let glyph = if *expanded {
            Glyph::ChevronDown
        } else {
            Glyph::ChevronRight
        };
        glyph.paint(ui.painter(), indicator_rect, color);
        if focus_visible(&trigger) {
            paint_focus_halo(
                ui.painter(),
                rect,
                rusty_theme::radius(tokens.radius_sm),
                &theme,
            );
        }
        // The trigger reaches 4 px before the lines (margin-inline-start: -4px) without
        // widening the trace.
        ui.allocate_rect(
            Rect::from_min_max(rect.min + vec2(pad.x, 0.0), rect.max),
            Sense::hover(),
        );
        if trigger.clicked() {
            *expanded = !*expanded;
        }
        let open = *expanded;
        let name = line.into_name();
        crate::common::access::widget_info(&trigger, &|| {
            let mut info = WidgetInfo::labeled(Role::Button, true, &name);
            info.selected = Some(open);
            info
        });
        let trigger = trigger.on_hover_cursor(egui::CursorIcon::PointingHand);
        let inner = open.then(|| details(ui, id.with("content"), content));
        TraceCollapsibleResponse {
            trigger,
            expanded: open,
            inner,
        }
    }
}

/// The details under a rule along the start edge, in muted text (`.ui-trace__collapsible-content`).
fn details<R>(ui: &mut Ui, id: Id, content: impl FnOnce(&mut Ui) -> R) -> R {
    let theme = Theme::of(ui);
    // margin-block: 6px 2px; margin-inline-start: 7px; padding-inline: 14px 4px
    let frame = egui::Frame::new().inner_margin(Margin {
        left: 21,
        right: 4,
        top: 0,
        bottom: 2,
    });
    let inner = ui.push_id(id, |ui| {
        let shown = frame.show(ui, |ui| {
            ui.visuals_mut().override_text_color = Some(theme.muted());
            content(ui)
        });
        let rect = shown.response.rect;
        ui.painter().vline(
            rect.min.x + 7.5,
            rect.y_range(),
            Stroke::new(1.0, theme.border()),
        );
        shown.inner
    });
    inner.inner
}
