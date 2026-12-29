//! The lab page's building blocks: a titled section with a short note over a framed stage.

use std::collections::VecDeque;

use egui::{Frame, Id, Margin, Pos2, Rect, RichText, Stroke, Ui};
use rusty_components::{Submission, Theme, theme::Weight};

use crate::Lab;

/// A section title the page drew this frame, for the outline beside the lab (RC-LABS-1.6).
#[derive(Clone, Debug, PartialEq)]
pub struct PageSection {
    /// Its place on the page and its title, so the id stays put while the lab redraws.
    pub id: String,
    /// The section's title.
    pub title: String,
    /// 1 for a top section, one more for each section it sits in.
    pub level: u8,
    /// The title's top on the screen this frame.
    pub top: f32,
}

/// The sections the page draws this frame, in order, and how deep the one being drawn sits.
#[derive(Clone, Debug, Default)]
struct PageSections {
    sections: Vec<PageSection>,
    depth: u8,
    /// The width of the page's own content, which a wide sample does not stretch.
    width: Option<f32>,
    layout: Option<Id>,
    stages: Vec<Option<Stage>>,
    active: [Option<Pos2>; 2],
    draw_all: bool,
}

/// Last pass's content bounds for a section without nested headings (RC-LABS-1.7).
#[derive(Clone, Copy, Debug)]
struct Stage {
    key: Id,
    rect: Rect,
}

fn page_sections_id() -> Id {
    Id::unique("lab-page-sections")
}

/// Starts a frame's record of the page's sections.
pub fn begin_page_sections(ui: &Ui, lab: Lab) {
    let ctx = ui.ctx();
    let theme = Theme::of(ui);
    let layout = Id::unique((
        lab,
        theme.flavor,
        theme.dark,
        ui.pixels_per_point().to_bits(),
        ui.available_width().to_bits(),
        ctx.content_rect().height().to_bits(),
    ));
    // Only independent samples can be skipped. Other labs use their stages to drive the
    // rest of the page (e.g. the tour needs its targets even when they are out of view).
    let independent = matches!(
        lab,
        Lab::Chart
            | Lab::Chat
            | Lab::ChatParts
            | Lab::ChatTranscript
            | Lab::Glyphs
            | Lab::LinkedLineChart
            | Lab::MessageScroller
            | Lab::PivotTable
            | Lab::StateMachineView
            | Lab::Table
            | Lab::TableRows
    );
    let draw_all = !independent
        || ctx.has_accesskit_node(egui::accesskit_root_id())
        || ui.input(|input| input.key_pressed(egui::Key::Tab));
    let active = [ctx.memory(egui::Memory::focused), ctx.dragged_id()].map(|id| {
        // The place alone: reading the response here takes the focus on a click elsewhere, before
        // the widgets drawn earlier than the focused one could see it, as they do in an application.
        id.and_then(|id| {
            ctx.viewport(|viewport| viewport.prev_pass.widgets.get(id).map(|w| w.rect.center()))
        })
    });
    ctx.data_mut(|data| {
        let page = data.get_temp_mut_or_default::<PageSections>(page_sections_id());
        if page.layout != Some(layout) {
            page.stages.clear();
            page.layout = Some(layout);
        }
        page.draw_all = draw_all;
        page.active = active;
        page.sections.clear();
        page.depth = 0;
        page.width = Some(ui.available_width());
    });
}

/// The sections the page drew since [`begin_page_sections`], in page order.
pub fn take_page_sections(ctx: &egui::Context) -> Vec<PageSection> {
    ctx.data_mut(|data| {
        let page = data.get_temp_mut_or_default::<PageSections>(page_sections_id());
        page.stages.truncate(page.sections.len());
        std::mem::take(&mut page.sections)
    })
}

/// A titled section: its title, a one-line note, then `content` on a framed stage.
pub fn section(ui: &mut Ui, title: &str, note: &str, content: impl FnOnce(&mut Ui)) {
    // One compiled body for the 440 sections, not one per closure.
    section_dyn(ui, title, note, Box::new(content));
}

fn section_dyn(ui: &mut Ui, title: &str, note: &str, content: Box<dyn FnOnce(&mut Ui) + '_>) {
    let theme = Theme::of(ui);
    let tokens = theme.tokens;
    ui.add_space(12.0);
    // RC-LABS-1.10: a sample wider than the page leaves the sections after it their width.
    let outer = with_page(ui, |page| page.width);
    let width = outer.map_or(ui.available_width(), |outer| {
        outer.min(ui.available_width())
    });
    let heading = text_line(
        ui,
        width,
        RichText::new(title)
            .font(theme.font(tokens.font_size_lg, Weight::Strong))
            .color(theme.text()),
    );
    let (index, key, previous) = ui.data_mut(|data| {
        let page = data.get_temp_mut_or_default::<PageSections>(page_sections_id());
        let index = page.sections.len();
        page.depth += 1;
        page.sections.push(PageSection {
            id: format!("{index}:{title}"),
            title: title.to_owned(),
            level: page.depth,
            top: heading.rect.top(),
        });
        let key = Id::unique((title, page.depth, width.to_bits()));
        if index == page.stages.len() {
            page.stages.push(None);
        }
        let previous = page.stages.get(index).copied().flatten().filter(|stage| {
            !page.draw_all
                && stage.key == key
                && !page
                    .active
                    .iter()
                    .flatten()
                    .any(|pos| stage.rect.contains(*pos))
        });
        (index, key, previous)
    });
    if !note.is_empty() {
        let note = RichText::new(note)
            .font(theme.font(tokens.font_size_md, Weight::Regular))
            .color(theme.muted());
        text_line(ui, width, note);
    }
    ui.add_space(4.0);
    let frame = Frame::new()
        .fill(theme.canvas())
        .stroke(Stroke::new(1.0, theme.border()))
        .corner_radius(rusty_components::theme::radius(tokens.radius_lg))
        .inner_margin(Margin::same(16));
    let inside = (width - frame.total_margin().sum().x).max(0.0);
    let stage = frame
        .show(ui, |ui| {
            ui.set_width(inside);
            with_page(ui, |page| page.width = Some(inside));
            if let Some(stage) = previous {
                // Keep the frame in the layout so scrolling and the following widget ids
                // stay stable. Test the bounds at this pass's position, after scrolling.
                let rect = Rect::from_min_size(ui.min_rect().min, stage.rect.size());
                if !ui.is_sizing_pass() && !ui.is_rect_visible(rect) {
                    ui.set_min_size(rect.size());
                    return rect;
                }
            }
            content(ui);
            ui.min_rect()
        })
        .inner;
    ui.data_mut(|data| {
        let page = data.get_temp_mut_or_default::<PageSections>(page_sections_id());
        // Always enter a parent so its children can register their outline entries.
        let entered = page.sections.len() == index + 1;
        if let Some(slot) = page.stages.get_mut(index) {
            *slot = entered.then_some(Stage { key, rect: stage });
        }
        page.depth = page.depth.saturating_sub(1);
        page.width = outer;
    });
}

fn with_page<R>(ui: &Ui, act: impl FnOnce(&mut PageSections) -> R) -> R {
    ui.data_mut(|data| act(data.get_temp_mut_or_default(page_sections_id())))
}

/// A text that wraps at `width`.
fn text_line(ui: &mut Ui, width: f32, text: RichText) -> egui::Response {
    ui.scope(|ui| {
        ui.set_max_width(width);
        ui.label(text)
    })
    .inner
}

/// What the samples of the open lab reported, newest last.
#[derive(Clone, Debug, Default)]
struct EventLog {
    lab: Option<Lab>,
    events: VecDeque<String>,
}

fn with_event_log<R>(ui: &Ui, act: impl FnOnce(&mut EventLog) -> R) -> R {
    let id = Id::unique("lab-event-log");
    ui.data_mut(|data| act(data.get_temp_mut_or_default(id)))
}

/// Logs what a sample reported, for the lab's Events section, which keeps the newest six.
pub fn log(ui: &Ui, event: impl Into<String>) {
    let event = event.into();
    with_event_log(ui, |log| {
        log.events.push_back(event);
        if log.events.len() > 6 {
            log.events.pop_front();
        }
    });
}

/// Logs what a sample reports for as long as it holds: once, while nothing else happens.
pub fn log_change(ui: &Ui, event: impl Into<String>) {
    let event = event.into();
    if with_event_log(ui, |log| log.events.back() != Some(&event)) {
        log(ui, event);
    }
}

/// Starts the log anew when another lab opens.
pub fn open_event_log(ui: &Ui, lab: Lab) {
    with_event_log(ui, |log| {
        if log.lab != Some(lab) {
            *log = EventLog {
                lab: Some(lab),
                events: VecDeque::new(),
            };
        }
    });
}

/// The Events section, once a sample of the open lab has reported something.
pub fn show_events(ui: &mut Ui) {
    let events = with_event_log(ui, |log| log.events.clone());
    if !events.is_empty() {
        let note = "What the samples reported, newest first.";
        section(ui, "Events", note, |ui| {
            for event in events.iter().rev() {
                caption(ui, event);
            }
        });
    }
}

/// Sample choices: each value, or none where it is empty.
pub fn chosen<const N: usize>(values: [&str; N]) -> [Option<String>; N] {
    values.map(|value| (!value.is_empty()).then(|| value.to_owned()))
}

/// Sample texts as a list.
pub fn texts<const N: usize>(values: [&str; N]) -> Vec<String> {
    values.map(str::to_owned).to_vec()
}

/// `items` with commas between them, or `none` when there are none.
pub fn listed<S: AsRef<str>>(items: impl IntoIterator<Item = S>, none: &str) -> String {
    let items: Vec<S> = items.into_iter().collect();
    if items.is_empty() {
        return none.to_owned();
    }
    let items: Vec<&str> = items.iter().map(AsRef::as_ref).collect();
    items.join(", ")
}

/// The first of a pair of samples, or the second when `second`.
pub const fn either<T>(pair: &[T; 2], second: bool) -> &T {
    let [first, other] = pair;
    if second { other } else { first }
}

/// The first of a pair of samples, or the second when `second`, to change.
pub const fn either_mut<T>(pair: &mut [T; 2], second: bool) -> &mut T {
    let [first, other] = pair;
    if second { other } else { first }
}

/// The sample at `n`, counting round the list again past its end.
#[expect(
    clippy::indexing_slicing,
    reason = "n % N is below N, and the const block proves N above 0 when it compiles"
)]
pub const fn cycled<T, const N: usize>(samples: &[T; N], n: usize) -> &T {
    const { assert!(N > 0, "a sample list is never empty") };
    &samples[n % N]
}

/// A muted caption beside or above a sample.
pub fn caption(ui: &mut Ui, text: &str) {
    let theme = Theme::of(ui);
    ui.label(
        RichText::new(text)
            .font(theme.font(theme.tokens.font_size_sm, Weight::Regular))
            .color(theme.muted()),
    );
}

/// What a sample last reported, or `hint` before it reports.
pub fn reported(ui: &mut Ui, event: Option<&String>, hint: &str) {
    caption(ui, event.map_or(hint, String::as_str));
}

/// A row of samples, wrapping when the stage is narrow.
pub fn row(ui: &mut Ui, content: impl FnOnce(&mut Ui)) {
    // Rows center their samples on the tallest control (32 px), like horizontal_wrapped does on
    // the interact height.
    let layout = egui::Layout::left_to_right(egui::Align::Center).with_main_wrap(true);
    let size = egui::vec2(ui.available_width(), 32.0);
    spaced(ui, size, layout, egui::vec2(12.0, 10.0), Box::new(content));
}

/// Lays `content` out in `size` with `spacing` between its parts: one compiled body for the rows
/// and columns of every lab.
fn spaced(
    ui: &mut Ui,
    size: egui::Vec2,
    layout: egui::Layout,
    spacing: egui::Vec2,
    content: Box<dyn FnOnce(&mut Ui) + '_>,
) {
    ui.allocate_ui_with_layout(size, layout, |ui| {
        ui.spacing_mut().item_spacing = spacing;
        content(ui);
    });
}

/// A row of samples aligned at their tops, so that their labels line up, wrapping when narrow.
pub fn row_top(ui: &mut Ui, content: impl FnOnce(&mut Ui)) {
    row_top_gap(ui, 16.0, content);
}

/// [`row_top`] with `gap` between the samples.
pub fn row_top_gap(ui: &mut Ui, gap: f32, content: impl FnOnce(&mut Ui)) {
    let layout = egui::Layout::left_to_right(egui::Align::Min).with_main_wrap(true);
    let size = egui::vec2(ui.available_width(), 0.0);
    spaced(ui, size, layout, egui::vec2(gap, 12.0), Box::new(content));
}

/// A column of `width` inside a row.
pub fn column(ui: &mut Ui, width: f32, content: impl FnOnce(&mut Ui)) {
    at_width(ui, width, |ui| {
        ui.spacing_mut().item_spacing = egui::vec2(8.0, 6.0);
        content(ui);
    });
}

/// `content` top down in a block of `width`.
pub fn at_width<R>(ui: &mut Ui, width: f32, content: impl FnOnce(&mut Ui) -> R) -> R {
    block(ui, egui::vec2(width, 0.0), content)
}

/// `content` top down in a block as wide as `size` and at least as tall.
#[expect(clippy::expect_used, reason = "the layout runs its closure once")]
pub fn block<R>(ui: &mut Ui, size: egui::Vec2, content: impl FnOnce(&mut Ui) -> R) -> R {
    let mut inner = None;
    block_dyn(ui, size, Box::new(|ui| inner = Some(content(ui))));
    inner.expect("a block draws its content once")
}

fn block_dyn(ui: &mut Ui, size: egui::Vec2, content: Box<dyn FnOnce(&mut Ui) + '_>) {
    let layout = egui::Layout::top_down(egui::Align::Min);
    ui.allocate_ui_with_layout(size, layout, |ui| {
        ui.set_width(size.x);
        content(ui);
    });
}

/// A value the lab's host answers with after a while: a save, more rows, a message accepted.
#[derive(Clone, Debug)]
pub struct Later<T>(Option<(f64, T)>);

impl<T> Default for Later<T> {
    fn default() -> Self {
        Self(None)
    }
}

impl<T> Later<T> {
    /// `value`, due in `seconds`.
    pub fn due_in(ui: &Ui, seconds: f64, value: T) -> Self {
        ui.ctx().request_repaint();
        Self(Some((ui.input(|input| input.time) + seconds, value)))
    }

    /// The value, once, when it is due; until then the page draws again at that time.
    pub fn take(&mut self, ui: &Ui) -> Option<T> {
        let now = ui.input(|input| input.time);
        let left = self.0.as_ref()?.0 - now;
        if left > 0.0 {
            let left = std::time::Duration::from_secs_f64(left);
            ui.ctx().request_repaint_after(left);
            return None;
        }
        self.0.take().map(|(_, value)| value)
    }

    /// The value while it is still to come.
    pub fn waiting(&self) -> Option<&T> {
        self.0.as_ref().map(|(_, value)| value)
    }

    /// Whether the value is still to come.
    pub fn is_waiting(&self) -> bool {
        self.0.is_some()
    }

    /// Pending while the value is still to come.
    pub fn submission(&self) -> Submission {
        if self.is_waiting() {
            Submission::Pending
        } else {
            Submission::Idle
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Context, RawInput, UiBuilder, vec2};

    /// Scroll a page of fixed-height samples through a viewport one sample tall.
    fn page(ctx: &Context, lab: Lab, width: f32, offset: f32) -> (Vec<PageSection>, Vec<usize>) {
        let mut sections = Vec::new();
        let mut drawn = Vec::new();
        let mut output = ctx.run_ui(RawInput::default(), |ui| {
            let viewport = Rect::from_min_size(Pos2::ZERO, vec2(width, 180.0));
            ui.set_clip_rect(viewport);
            let mut child =
                ui.new_child(UiBuilder::new().max_rect(viewport.translate(vec2(0.0, -offset))));
            let ui = &mut child;
            begin_page_sections(ui, lab);
            section(ui, "First", "", |ui| {
                drawn.push(0);
                ui.set_min_height(240.0);
                ui.interact(ui.min_rect(), Id::unique("first"), egui::Sense::click());
            });
            section(ui, "Parent", "", |ui| {
                section(ui, "Second", "", |ui| {
                    drawn.push(1);
                    ui.set_min_height(240.0);
                });
            });
            section(ui, "Third", "", |ui| {
                drawn.push(2);
                ui.set_min_height(240.0);
            });
            sections = take_page_sections(ctx);
            for section in &mut sections {
                section.top += offset;
            }
        });
        output.textures_delta.clear();
        (sections, drawn)
    }

    // The log keeps the newest six events of the open lab, and another lab starts its own.
    #[test]
    fn the_event_log_follows_the_open_lab() {
        let ctx = Context::default();
        let run = |act: &dyn Fn(&Ui)| {
            let mut events = VecDeque::new();
            let mut output = ctx.run_ui(RawInput::default(), |ui| {
                act(ui);
                events = with_event_log(ui, |log| log.events.clone());
            });
            output.textures_delta.clear();
            events
        };
        let kept = run(&|ui| {
            open_event_log(ui, Lab::Button);
            for n in 1..=8 {
                log(ui, format!("event {n}"));
            }
            log_change(ui, "event 8");
        });
        assert_eq!(kept, [3, 4, 5, 6, 7, 8].map(|n| format!("event {n}")));
        assert_eq!(run(&|ui| open_event_log(ui, Lab::Button)), kept);
        assert!(run(&|ui| open_event_log(ui, Lab::Link)).is_empty());
    }

    // RC-LABS-1.7: scrolling a focused control out of view keeps it registered.
    #[test]
    fn scrolling_keeps_the_focused_sample_live() {
        let ctx = Context::default();
        let (sections, _) = page(&ctx, Lab::Chat, 600.0, 0.0);
        let first = Id::unique("first");
        ctx.memory_mut(|memory| memory.request_focus(first));
        let (_, drawn) = page(&ctx, Lab::Chat, 600.0, sections[3].top);
        assert_eq!(drawn, [0, 2]);
        assert!(ctx.memory(|memory| memory.has_focus(first)));
    }

    // RC-LABS-1.7: a page keeps the focused sample live without taking its focus early: in the
    // frame of a click elsewhere, a control drawn first still sees it focused, as in an application.
    #[test]
    fn a_click_elsewhere_ends_the_focus_when_the_focused_control_draws() {
        let run = |begin: fn(&Ui)| {
            let ctx = Context::default();
            let (elsewhere, field) = (Id::unique("elsewhere"), Id::unique("field"));
            let frame = |events: Vec<egui::Event>| {
                let mut seen = false;
                let input = RawInput {
                    events,
                    ..RawInput::default()
                };
                let mut output = ctx.run_ui(input, |ui| {
                    begin(ui);
                    seen = ui.memory(|memory| memory.has_focus(field));
                    let half = Rect::from_min_size(Pos2::ZERO, vec2(100.0, 100.0));
                    ui.interact(half, elsewhere, egui::Sense::click());
                    let below = half.translate(vec2(0.0, 100.0));
                    ui.interact(below, field, egui::Sense::click());
                    take_page_sections(ui.ctx());
                });
                output.textures_delta.clear();
                seen
            };
            frame(Vec::new());
            ctx.memory_mut(|memory| memory.request_focus(field));
            let pos = Pos2::new(50.0, 50.0);
            frame(vec![egui::Event::PointerMoved(pos)]);
            let button = |pressed| egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            };
            let pressed = frame(vec![button(true)]);
            let released = frame(vec![button(false)]);
            let after = frame(Vec::new());
            [pressed, released, after]
        };
        assert_eq!(run(|_| {}), [true, true, false], "an application");
        assert_eq!(
            run(|ui| begin_page_sections(ui, Lab::Chat)),
            [true, true, false],
            "a lab"
        );
    }

    // RC-LABS-1.6, RC-LABS-1.7: the work follows the viewport, including a nested
    // sample, without moving the headings that the outline jumps to.
    #[test]
    fn scrolling_reuses_offscreen_sizes_and_keeps_the_outline() {
        let ctx = Context::default();
        let (all, drawn) = page(&ctx, Lab::Chat, 600.0, 0.0);
        assert_eq!(drawn, [0, 1, 2]);
        for (sample, heading) in [0, 2, 3].into_iter().enumerate() {
            let (sections, drawn) = page(&ctx, Lab::Chat, 600.0, all[heading].top);
            assert_eq!(sections, all);
            assert_eq!(drawn, [sample]);
        }
    }

    // RC-LABS-1.7: remeasure after a resize or a lab change, and build a complete
    // accessibility tree even for a previously measured page.
    #[test]
    fn measurements_belong_to_one_layout_and_never_hide_accessible_controls() {
        let ctx = Context::default();
        let draw = |lab, width| page(&ctx, lab, width, 0.0).1;
        assert_eq!(draw(Lab::Chat, 600.0), [0, 1, 2]);
        assert_eq!(draw(Lab::Chat, 600.0), [0]);
        assert_eq!(draw(Lab::Chat, 480.0), [0, 1, 2]);
        assert_eq!(draw(Lab::Chart, 480.0), [0, 1, 2]);
        assert_eq!(draw(Lab::Chart, 480.0), [0]);
        assert_eq!(draw(Lab::Tour, 480.0), [0, 1, 2]);
        assert_eq!(draw(Lab::Tour, 480.0), [0, 1, 2]);
        assert_eq!(draw(Lab::Chat, 480.0), [0, 1, 2]);
        assert_eq!(draw(Lab::Chat, 480.0), [0]);
        ctx.enable_accesskit();
        assert_eq!(draw(Lab::Chat, 480.0), [0, 1, 2]);
    }
}
