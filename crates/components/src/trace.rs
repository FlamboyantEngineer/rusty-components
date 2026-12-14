//! Trace: what an agent did, one line per step, with collapsible details (`specs/TRACE.md`).

use egui::{
    Align, Id, Layout, Margin, Rect, Response, Role, Sense, Stroke, Ui, UiBuilder, Vec2,
    WidgetInfo, vec2,
};
use rusty_theme::{Theme, Weight};

use crate::{Glyph, Spinner, common::focus_visible, common::paint_focus_halo, fit::one_line};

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
}

/// One step: an icon, a title and a description after it, such as its duration
/// (RC-TRACE-1.1).
#[derive(Clone, Debug)]
#[must_use = "add it with `trace.line(line)`"]
pub struct TraceLine {
    title: String,
    description: Option<String>,
    icon: Option<TraceIcon>,
    status: TraceStatus,
}

impl TraceLine {
    /// A line reading `title`.
    pub fn new(title: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            description: None,
            icon: None,
            status: TraceStatus::Done,
        }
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
        let font = theme.font(tokens.font_size_md, Weight::Regular);
        let base = match self.status {
            TraceStatus::Error => tokens.danger.color(),
            _ if hovered => theme.text(),
            _ => theme.muted(),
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
            }
            x += icon_size + gap;
        }
        let description = self
            .description
            .as_ref()
            .map(|text| crate::common::galley(ui, text.as_str(), font.clone()));
        let reserved = description
            .as_ref()
            .map_or(0.0, |galley| galley.size().x + gap);
        let (title, _) = one_line(
            ui,
            &self.title,
            font.clone(),
            title_color,
            (min.x + max_width - x - reserved).max(0.0),
        );
        let text_y = min.y + (height - title.size().y) / 2.0;
        let title_width = title.size().x;
        painter.galley(egui::pos2(x, text_y), title, title_color);
        x += title_width;
        if let Some(description) = description {
            x += gap;
            let width = description.size().x;
            painter.galley(egui::pos2(x, text_y), description, base);
            x += width;
        }
        vec2(x - min.x, height)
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
        ui.with_layout(Layout::top_down(Align::Min), |ui| {
            // .ui-trace { gap: 6px }
            ui.spacing_mut().item_spacing.y = 6.0;
            content(&mut TraceUi { ui })
        })
        .inner
    }
}

/// Adds the steps of a [`Trace`].
pub struct TraceUi<'u> {
    ui: &'u mut Ui,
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
        response.widget_info(|| WidgetInfo::labeled(Role::Label, true, &name));
        response
    }

    /// Adds a step whose details `content` draws while expanded, collapsed at first; the trace
    /// keeps whether it is open (RC-TRACE-2.1).
    pub fn collapsible<R>(
        &mut self,
        line: TraceLine,
        content: impl FnOnce(&mut Ui) -> R,
    ) -> TraceCollapsibleResponse<R> {
        let id = self
            .ui
            .make_persistent_id(("trace-collapsible", &line.title));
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
        let trigger = ui.interact(rect, id, Sense::click());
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
        trigger.widget_info(|| {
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
