//! Chat activity: what an assistant does while it answers (`specs/CHAT-ACTIVITY.md`). Reasoning
//! and groups of steps are trace steps that open while the work goes on and collapse once it
//! ends; a plan lists steps that each say where they stand; a status line says what the
//! assistant does now.

mod announce;
mod plan;
mod status_line;

use egui::{Id, Rect, Response, Ui, accesskit::Role};
use rusty_theme::Theme;

use crate::common::access::accesskit_node;
use crate::common::memory;
use crate::{AnimatedGlyph, Glyph, Markdown, Trace, TraceIcon, TraceLine, TraceStatus, strings};

pub use plan::{ChatPlan, ChatPlanStep, PlanStepStatus};
pub use status_line::{ChatStatusLine, StatusLineActivity, StatusLineIcon};

/// What a tool call does, which picks its glyph and how a group of steps sums it up.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "persistence", derive(serde::Serialize, serde::Deserialize))]
pub enum ChatToolKind {
    /// Reads a file.
    Read,
    /// Edits a file.
    Edit,
    /// Runs a command.
    Command,
    /// Runs a search.
    Search,
    /// Fetches a page.
    Fetch,
    /// Anything else.
    #[default]
    Other,
}

impl ChatToolKind {
    /// The kind's drawn glyph (`toolCallKindGlyphs`). Succeeded calls and ended groups draw the
    /// first frame of [`Self::animated_glyph`] instead (RC-GLYPH-3.5).
    #[must_use]
    pub fn glyph(self) -> Glyph {
        match self {
            Self::Read => Glyph::BookOpen,
            Self::Edit => Glyph::PencilSquare,
            Self::Command => Glyph::CommandLine,
            Self::Search => Glyph::MagnifyingGlass,
            Self::Fetch => Glyph::GlobeAlt,
            Self::Other => Glyph::Wrench,
        }
    }

    /// The kind's animated glyph, shown while a call of the kind runs (`animatedKindGlyphs`,
    /// RC-GLYPH-3.4): a read turns the pages of an open book; an edit writes a document, so it
    /// shows the document being generated.
    #[must_use]
    pub fn animated_glyph(self) -> AnimatedGlyph {
        match self {
            Self::Read => AnimatedGlyph::Book,
            Self::Edit => AnimatedGlyph::FileText,
            Self::Command => AnimatedGlyph::Terminal,
            Self::Search => AnimatedGlyph::Search,
            Self::Fetch => AnimatedGlyph::Globe,
            Self::Other => AnimatedGlyph::Wrench,
        }
    }

    /// The kind's name in the strings (`read`, `edit`, …).
    #[must_use]
    pub fn key(self) -> &'static str {
        match self {
            Self::Read => "read",
            Self::Edit => "edit",
            Self::Command => "command",
            Self::Search => "search",
            Self::Fetch => "fetch",
            Self::Other => "other",
        }
    }
}

/// Reasoning `Streaming` in, or `Complete`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "persistence", derive(serde::Serialize, serde::Deserialize))]
pub enum ReasoningStatus {
    /// Still coming in: open, busy and labelled by its title or "Thinking…".
    #[default]
    Streaming,
    /// Done: collapsed to how long it took.
    Complete,
}

/// How reasoning text draws.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "persistence", derive(serde::Serialize, serde::Deserialize))]
pub enum ReasoningFormat {
    /// As Markdown: the default.
    #[default]
    Markdown,
    /// As written.
    Plain,
}

/// What an activity disclosure did this frame.
#[derive(Debug)]
pub struct ActivityResponse {
    /// The trigger button.
    pub trigger: Response,
    /// Whether the panel shows.
    pub expanded: bool,
    /// The state the reader asked for this frame, also while the caller holds the choice.
    pub toggled: Option<bool>,
    /// The address of a link in the reasoning the reader followed this frame, for the host to follow one of its
    /// own, such as `#record`: outside a web page a relative address is only reported.
    pub clicked_link: Option<String>,
}

/// Whether an activity part is open: the caller's or the reader's choice, else open while the
/// work goes on (when it expands on its own) or while focus is inside the panel
/// (RC-CHAT-ACTIVITY-1.5).
struct Expansion<'a> {
    id: Id,
    choice: Option<&'a mut Option<bool>>,
    default_expanded: Option<bool>,
    automatic: bool,
}

/// The reader's choice to open or close a disclosure, kept where the caller holds none.
#[derive(Clone, Copy, Default)]
pub(crate) struct Choice {
    choice: Option<bool>,
    seeded: bool,
}

impl Choice {
    /// The choice to follow: the caller's `held` one, else this; the first frame sets it to
    /// `default`, when there is one.
    pub(crate) fn follow<'c>(
        &'c mut self,
        held: Option<&'c mut Option<bool>>,
        default: Option<bool>,
    ) -> &'c mut Option<bool> {
        let first = !std::mem::replace(&mut self.seeded, true);
        let choice = held.unwrap_or(&mut self.choice);
        if first && default.is_some() {
            *choice = default;
        }
        choice
    }
}

/// What an expansion keeps between frames when the caller holds no choice.
#[derive(Clone, Copy, Default)]
struct Kept {
    choice: Choice,
    /// The panel's rect last frame, to tell whether focus is inside it.
    panel: Option<Rect>,
}

impl Expansion<'_> {
    /// Draws the disclosure: `line` in the trigger, `content` in the panel, a group named by
    /// `label`, busy while `busy`.
    fn show(
        self,
        ui: &mut Ui,
        line: TraceLine,
        active: bool,
        label: &str,
        busy: bool,
        content: &mut dyn FnMut(&mut Ui),
    ) -> ActivityResponse {
        let Self {
            id,
            choice,
            default_expanded,
            automatic,
        } = self;
        let mut kept: Kept = memory::load(ui.ctx(), id).unwrap_or_default();
        let mut own = kept.choice;
        let choice = own.follow(choice, default_expanded);
        let focus_within = crate::common::focus_within(ui.ctx(), kept.panel);
        let mut open = choice.unwrap_or((automatic && active) || focus_within);
        let before = open;
        let mut panel_rect = None;
        let shown = ui
            .push_id(id, |ui| {
                Trace::new().show(ui, |trace| {
                    trace.collapsible_with(line, &mut open, |ui| {
                        let node = ui.unique_id();
                        accesskit_node(ui.ctx(), node, &mut |node| {
                            node.set_role(Role::Group);
                            node.set_label(label);
                            if busy {
                                node.set_busy();
                            }
                        });
                        let inner = ui.scope(|ui| content(ui)).response.rect;
                        panel_rect = Some(inner);
                    })
                })
            })
            .inner;
        let expanded = shown.expanded;
        accesskit_node(ui.ctx(), shown.trigger.id, &mut |node| {
            node.set_expanded(expanded);
        });
        let toggled = (open != before).then_some(open);
        if let Some(open) = toggled {
            *choice = Some(open);
        }
        kept.panel = panel_rect;
        kept.choice = own;
        memory::store(ui.ctx(), id, kept);
        ActivityResponse {
            trigger: shown.trigger,
            expanded: shown.expanded,
            toggled,
            clicked_link: None,
        }
    }
}

/// The builder options reasoning and steps share.
macro_rules! expansion_options {
    () => {
        /// Holds the reader's choice (`isExpanded`): `None` follows the progress, `Some` wins
        /// over it, and the reader's presses write it. Without it the widget keeps the choice.
        pub fn expanded(mut self, choice: &'a mut Option<bool>) -> Self {
            self.choice = Some(choice);
            self
        }

        /// Starts open or closed whatever the progress, as if the reader had chosen.
        pub fn default_expanded(mut self, expanded: bool) -> Self {
            self.default_expanded = Some(expanded);
            self
        }

        /// Opens on its own while the work goes on (`expandsAutomatically`, the default).
        pub fn expands_automatically(mut self, automatic: bool) -> Self {
            self.automatic = automatic;
            self
        }
    };
}

/// An assistant's reasoning, open while it streams in and collapsed to how long it took once
/// complete (RC-CHAT-ACTIVITY-1).
#[must_use = "show it with `.show(ui)`"]
pub struct ChatReasoning<'a> {
    id_salt: egui::IdSalt,
    text: &'a str,
    status: ReasoningStatus,
    title: Option<&'a str>,
    duration_ms: Option<u64>,
    format: ReasoningFormat,
    show_spinner: bool,
    choice: Option<&'a mut Option<bool>>,
    default_expanded: Option<bool>,
    automatic: bool,
    images: crate::MarkupImagePolicy,
}

impl<'a> ChatReasoning<'a> {
    /// Reasoning reading `text`; `id_salt` tells reasoning parts apart.
    pub fn new(id_salt: impl std::hash::Hash + std::fmt::Debug, text: &'a str) -> Self {
        Self {
            id_salt: egui::IdSalt::new(id_salt),
            text,
            status: ReasoningStatus::Streaming,
            title: None,
            duration_ms: None,
            format: ReasoningFormat::Markdown,
            show_spinner: false,
            choice: None,
            default_expanded: None,
            automatic: true,
            images: crate::MarkupImagePolicy::Show,
        }
    }

    /// Streaming (the default) or complete.
    pub fn status(mut self, status: ReasoningStatus) -> Self {
        self.status = status;
        self
    }

    /// What the reasoning is about now; labels it while it streams.
    pub fn title(mut self, title: Option<&'a str>) -> Self {
        self.title = title.filter(|title| !title.is_empty());
        self
    }

    /// How long it took, in milliseconds, once complete.
    pub fn duration_ms(mut self, duration: Option<u64>) -> Self {
        self.duration_ms = duration;
        self
    }

    /// Markdown (the default) or plain text.
    pub fn format(mut self, format: ReasoningFormat) -> Self {
        self.format = format;
        self
    }

    /// What Markdown images in the reasoning draw
    /// (RC-CHAT-PARTS-2.6): the picture, fetched from its address once it comes near the view (the
    /// default), or, for writers the reader does not trust, a link, which fetches nothing until
    /// the reader follows it ([`crate::MarkupImagePolicy::Link`]).
    pub fn images(mut self, images: crate::MarkupImagePolicy) -> Self {
        self.images = images;
        self
    }

    /// Shows a busy indicator after the label while it streams (off by default; the label
    /// shimmers).
    pub fn show_spinner(mut self, show: bool) -> Self {
        self.show_spinner = show;
        self
    }

    expansion_options!();

    /// Draws the reasoning.
    pub fn show(self, ui: &mut Ui) -> ActivityResponse {
        let streaming = self.status == ReasoningStatus::Streaming;
        let label = if streaming {
            self.title
                .unwrap_or(strings::CHAT_REASONING_STREAMING)
                .to_owned()
        } else {
            strings::chat_reasoning_complete(whole_seconds(self.duration_ms))
        };
        let line = activity_line(ui, &label, streaming)
            .trailing((streaming && self.show_spinner).then_some(TraceIcon::Spinner));
        let id = ui.make_persistent_id(("chat-reasoning", &self.id_salt));
        let (text, format, images) = (self.text, self.format, self.images);
        let mut clicked_link = None;
        let shown = Expansion {
            id,
            choice: self.choice,
            default_expanded: self.default_expanded,
            automatic: self.automatic,
        }
        .show(ui, line, streaming, &label, streaming, &mut |ui| {
            clicked_link = reasoning_text(ui, id, text, format, images);
        });
        ActivityResponse {
            clicked_link,
            ..shown
        }
    }
}

/// The reasoning text in muted small type (`.ui-chat-reasoning__text`). Answers the link followed.
fn reasoning_text(
    ui: &mut Ui,
    id: Id,
    text: &str,
    format: ReasoningFormat,
    images: crate::MarkupImagePolicy,
) -> Option<String> {
    let theme = Theme::of(ui);
    let size = theme.tokens.font_size_sm;
    ui.style_mut().override_font_id = Some(theme.font(size, rusty_theme::Weight::Regular));
    ui.visuals_mut().override_text_color = Some(theme.muted());
    match format {
        ReasoningFormat::Markdown => {
            Markdown::new(id.with("text"), text)
                .images(images)
                .show(ui)
                .clicked_link
        }
        ReasoningFormat::Plain => {
            ui.add(egui::Label::new(text).wrap());
            None
        }
    }
}

/// How many tool calls of one kind a run made.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StepsAction {
    /// The kind of call.
    pub kind: ChatToolKind,
    /// How many.
    pub count: usize,
}

/// The consecutive reasoning and tool calls of one reply folded into one disclosure: open while
/// the run goes on, collapsed once it ends to a line summing up what it did (RC-CHAT-ACTIVITY-2).
#[must_use = "show it with `.show(ui, |ui| …)`"]
pub struct ChatSteps<'a> {
    id_salt: egui::IdSalt,
    running: bool,
    title: Option<&'a str>,
    duration_ms: Option<u64>,
    actions: &'a [StepsAction],
    undone_count: usize,
    running_kind: Option<ChatToolKind>,
    animates_glyph: bool,
    complete_label: Option<&'a str>,
    glyph_kind: Option<ChatToolKind>,
    choice: Option<&'a mut Option<bool>>,
    default_expanded: Option<bool>,
    automatic: bool,
}

impl<'a> ChatSteps<'a> {
    /// A group of steps; `id_salt` tells groups apart.
    pub fn new(id_salt: impl std::hash::Hash + std::fmt::Debug) -> Self {
        Self {
            id_salt: egui::IdSalt::new(id_salt),
            running: false,
            title: None,
            duration_ms: None,
            actions: &[],
            undone_count: 0,
            running_kind: None,
            animates_glyph: true,
            complete_label: None,
            glyph_kind: None,
            choice: None,
            default_expanded: None,
            automatic: true,
        }
    }

    /// The kind of the latest running tool call: while the group runs, its busy indicator is that
    /// kind's animated glyph in place of the spinner (`runningKind`, RC-GLYPH-3.4).
    pub fn running_kind(mut self, kind: Option<ChatToolKind>) -> Self {
        self.running_kind = kind;
        self
    }

    /// Unless false, the running kind's animated glyph replaces the spinner (`animatesGlyph`).
    pub fn animates_glyph(mut self, animates: bool) -> Self {
        self.animates_glyph = animates;
        self
    }

    /// Labels the run once it ended, in place of the summary of its actions (`completeLabel`,
    /// RC-CHAT-ACTIVITY-2.6).
    pub fn complete_label(mut self, label: Option<&'a str>) -> Self {
        self.complete_label = label.filter(|label| !label.is_empty());
        self
    }

    /// The kind whose glyph leads the line, in place of the first action's (`glyphKind`,
    /// RC-CHAT-ACTIVITY-2.6): animated while the run goes on, with no busy indicator after the
    /// label, and still once it ended. Where the glyph cannot move (`animates_glyph` false,
    /// reduced motion) it stays still and the busy indicator stays after the label.
    pub fn glyph_kind(mut self, kind: Option<ChatToolKind>) -> Self {
        self.glyph_kind = kind;
        self
    }

    /// The run goes on: open and busy.
    pub fn running(mut self, running: bool) -> Self {
        self.running = running;
        self
    }

    /// What the run is doing now; labels it while it runs.
    pub fn title(mut self, title: Option<&'a str>) -> Self {
        self.title = title.filter(|title| !title.is_empty());
        self
    }

    /// How long the run took; labels a run that ended without actions.
    pub fn duration_ms(mut self, duration: Option<u64>) -> Self {
        self.duration_ms = duration;
        self
    }

    /// What the run did, by kind of tool call in order. A kind with the count 0 is not told; the
    /// first one's glyph still leads the line.
    pub fn actions(mut self, actions: &'a [StepsAction]) -> Self {
        self.actions = actions;
        self
    }

    /// How many tool calls did not succeed, told after the actions (`undoneCount`,
    /// RC-CHAT-ACTIVITY-2.3).
    pub fn undone_count(mut self, count: usize) -> Self {
        self.undone_count = count;
        self
    }

    expansion_options!();

    /// Draws the group with `steps` in its panel.
    pub fn show(self, ui: &mut Ui, steps: impl FnOnce(&mut Ui)) -> ActivityResponse {
        let mut steps = Some(steps);
        self.show_steps(ui, &mut |ui| {
            if let Some(steps) = steps.take() {
                steps(ui);
            }
        })
    }

    // One copy of the body for every caller's closure (generic shell).
    fn show_steps(self, ui: &mut Ui, steps: &mut dyn FnMut(&mut Ui)) -> ActivityResponse {
        let label = if self.running {
            self.title.unwrap_or(strings::CHAT_STEPS_RUNNING).to_owned()
        } else if let Some(label) = self.complete_label {
            label.to_owned()
        } else {
            let phrases: Vec<String> = self
                .actions
                .iter()
                .filter(|action| action.count > 0)
                .map(|action| {
                    strings::chat_steps_action(action.kind.key(), action.count).to_owned()
                })
                .chain(
                    (self.undone_count > 0).then(|| strings::chat_steps_undone(self.undone_count)),
                )
                .collect();
            strings::chat_steps_complete(&phrases, whole_seconds(self.duration_ms))
        };
        let moves = self.animates_glyph && !crate::glyph::animated::is_reduced_motion(ui);
        let (lead, busy) = steps_icons(&self, moves);
        let mut line = activity_line(ui, &label, self.running).trailing(busy);
        if let Some(lead) = lead {
            line = line.icon(lead);
        }
        let id = ui.make_persistent_id(("chat-steps", &self.id_salt));
        Expansion {
            id,
            choice: self.choice,
            default_expanded: self.default_expanded,
            automatic: self.automatic,
        }
        .show(ui, line, self.running, &label, false, &mut |ui| {
            // .ui-chat-steps__panel { gap: 2px }
            ui.spacing_mut().item_spacing.y = 2.0;
            steps(ui);
        })
    }
}

/// The icons of a group's line: the glyph that leads it and the busy indicator after its label
/// (RC-CHAT-ACTIVITY-2.2, 2.6). `moves` is whether glyphs may animate.
fn steps_icons(steps: &ChatSteps<'_>, moves: bool) -> (Option<TraceIcon>, Option<TraceIcon>) {
    let animate =
        |kind: Option<ChatToolKind>| kind.map(ChatToolKind::animated_glyph).filter(|_| moves);
    let lead_animated = animate(steps.glyph_kind).filter(|_| steps.running);
    let busy = (steps.running && lead_animated.is_none())
        .then_some(animate(steps.running_kind).map_or(TraceIcon::Spinner, TraceIcon::Animated));
    let lead = lead_animated.map(TraceIcon::Animated).or_else(|| {
        steps
            .glyph_kind
            .or_else(|| steps.actions.first().map(|action| action.kind))
            .map(|kind| TraceIcon::Still(kind.animated_glyph()))
    });
    (lead, busy)
}

/// The trigger's line: the label at the activity's small size, shimmering while active.
fn activity_line(ui: &Ui, label: &str, active: bool) -> TraceLine {
    let size = Theme::of(ui).tokens.font_size_sm;
    TraceLine::new(label)
        .font_size(size)
        .shimmer(active)
        .status(if active {
            TraceStatus::Running
        } else {
            TraceStatus::Done
        })
}

/// A duration in milliseconds as whole seconds, rounded.
fn whole_seconds(duration_ms: Option<u64>) -> Option<u64> {
    duration_ms.map(|ms| (ms + 500) / 1000)
}

pub(crate) use announce::{show_announcements, throttled_announce};

#[cfg(test)]
mod tests {
    use super::*;

    const SEARCHES: [StepsAction; 1] = [StepsAction {
        kind: ChatToolKind::Search,
        count: 2,
    }];
    const MIXED: [StepsAction; 2] = [
        StepsAction {
            kind: ChatToolKind::Search,
            count: 1,
        },
        StepsAction {
            kind: ChatToolKind::Edit,
            count: 1,
        },
    ];

    // RC-CHAT-ACTIVITY-2.2: a group running an edit shows the animated document after its label.
    #[test]
    fn a_running_edit_shows_the_animated_document() {
        let running = ChatSteps::new("g")
            .running(true)
            .running_kind(Some(ChatToolKind::Edit))
            .actions(&MIXED);
        assert_eq!(
            steps_icons(&running, true).1,
            Some(TraceIcon::Animated(AnimatedGlyph::FileText))
        );
        assert_eq!(steps_icons(&running, false).1, Some(TraceIcon::Spinner));
    }

    // RC-CHAT-ACTIVITY-2.6: a group led by its kind animates that glyph in place while it runs,
    // with no busy indicator after the label, and shows it still once it ended or for reduced
    // motion, where the busy indicator comes back.
    #[test]
    fn a_glyph_kind_leads_the_group() {
        let running = ChatSteps::new("g")
            .running(true)
            .running_kind(Some(ChatToolKind::Read))
            .glyph_kind(Some(ChatToolKind::Search))
            .actions(&SEARCHES);
        assert_eq!(
            steps_icons(&running, true),
            (Some(TraceIcon::Animated(AnimatedGlyph::Search)), None)
        );
        assert_eq!(
            steps_icons(&running, false),
            (
                Some(TraceIcon::Still(AnimatedGlyph::Search)),
                Some(TraceIcon::Spinner)
            )
        );
        let ended = ChatSteps::new("g")
            .glyph_kind(Some(ChatToolKind::Search))
            .actions(&SEARCHES);
        assert_eq!(
            steps_icons(&ended, true),
            (Some(TraceIcon::Still(AnimatedGlyph::Search)), None)
        );
    }

    // RC-CHAT-ACTIVITY-2.1, RC-CHAT-ACTIVITY-2.2: without a glyph kind a group keeps its first
    // action's glyph and the running call's animated glyph after its label.
    #[test]
    fn a_group_without_a_glyph_kind_keeps_its_defaults() {
        let running = ChatSteps::new("g")
            .running(true)
            .running_kind(Some(ChatToolKind::Search))
            .actions(&MIXED);
        assert_eq!(
            steps_icons(&running, true),
            (
                Some(TraceIcon::Still(AnimatedGlyph::Search)),
                Some(TraceIcon::Animated(AnimatedGlyph::Search))
            )
        );
    }
}
