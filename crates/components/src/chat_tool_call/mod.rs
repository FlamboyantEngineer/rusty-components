//! Chat tool call: one call of a tool by an assistant, a collapsible card with the call's
//! status, label and duration over its arguments and result, and the reader's approval when the
//! call asks for it (`specs/CHAT-TOOL-CALL.md`).

mod approval;
mod body;
mod format;

use crate::common::access::accesskit_node;
use crate::common::focus_within;
use crate::common::memory;
use crate::{chat_activity::Choice, common::setters};
use egui::{
    Align2, Color32, CornerRadius, FontId, Frame, Pos2, Rect, Response, Sense, Stroke, Ui, Vec2,
    accesskit::Role, text::LayoutJob, vec2,
};
use rusty_theme::{Theme, Weight};

use crate::{
    AnimatedGlyph, Badge, ChatToolKind, Glyph, Size, Spinner, Tone,
    common::{focus_visible, paint_focus_halo, paint_focus_inset},
    glyph::animated::is_reduced_motion,
    strings,
};

pub use format::{duration_long, duration_short, format_tool_name, format_tool_value};

/// Where a tool call stands (`data-status`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "persistence", derive(serde::Serialize, serde::Deserialize))]
pub enum ToolCallStatus {
    /// Waiting to run.
    #[default]
    Pending,
    /// Running: the card is busy.
    Running,
    /// Waiting for the reader's approval.
    ApprovalRequested,
    /// Done.
    Succeeded,
    /// Failed, with its error in the body.
    Failed,
    /// The reader refused it.
    Denied,
    /// Stopped before it ended.
    Cancelled,
}

impl ToolCallStatus {
    fn key(self) -> &'static str {
        match self {
            Self::Pending => "pending",
            Self::Running => "running",
            Self::ApprovalRequested => "approval-requested",
            Self::Succeeded => "succeeded",
            Self::Failed => "failed",
            Self::Denied => "denied",
            Self::Cancelled => "cancelled",
        }
    }

    /// The call is still at work or waits: pending, running or asking.
    #[must_use]
    pub fn is_active(self) -> bool {
        matches!(
            self,
            Self::Pending | Self::Running | Self::ApprovalRequested
        )
    }
}

/// The reader's decision on an approval.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "persistence", derive(serde::Serialize, serde::Deserialize))]
pub enum ApprovalDecision {
    /// Let it run once.
    Approved,
    /// Refused.
    Denied,
    /// Let it run from now on.
    Always,
}

/// A call's approval: the request and, once made, the decision.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[cfg_attr(feature = "persistence", derive(serde::Serialize, serde::Deserialize))]
pub struct ToolApproval {
    /// The decision, once made.
    pub decision: Option<ApprovalDecision>,
    /// The reader's reason for a denial.
    pub reason: Option<String>,
    /// Where Always allow applies, such as `this conversation`.
    pub scope_label: Option<String>,
    /// The call ran without asking because it was always allowed: an Auto-approved badge.
    pub auto_approved: bool,
}

/// The data of one tool call.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[cfg_attr(feature = "persistence", derive(serde::Serialize, serde::Deserialize))]
pub struct ToolCallData {
    /// Identifies the call; the reader's choices belong to it.
    pub id: String,
    /// The tool's name, which labels the call without a `label`.
    pub name: String,
    /// A label in place of the one derived from the name.
    pub label: Option<String>,
    /// What the call acted on, such as a command, a path or a query.
    pub target: Option<String>,
    /// What the call does.
    pub kind: ChatToolKind,
    /// Where it stands.
    pub status: ToolCallStatus,
    /// The arguments, as JSON text or any text.
    pub args: Option<String>,
    /// The result, as JSON text or any text.
    pub result: Option<String>,
    /// What went wrong, for a failed call.
    pub error: Option<String>,
    /// How long it ran.
    pub duration_ms: Option<u64>,
    /// The approval it asked for.
    pub approval: Option<ToolApproval>,
    /// What provides the tool, such as an integration, whose letter a call of kind `Other`
    /// shows once it succeeded.
    pub source: Option<String>,
}

impl ToolCallData {
    /// A pending call `id` of tool `name`.
    pub fn new(id: impl Into<String>, name: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            ..Self::default()
        }
    }

    /// The call's label: its own, else one derived from its name.
    #[must_use]
    pub fn display_label(&self) -> String {
        self.label
            .clone()
            .filter(|label| !label.is_empty())
            .unwrap_or_else(|| format_tool_name(&self.name))
    }

    /// The approval waits for the reader.
    #[must_use]
    pub fn approval_pending(&self) -> bool {
        self.status == ToolCallStatus::ApprovalRequested
            && self
                .approval
                .as_ref()
                .is_none_or(|approval| approval.decision.is_none())
    }
}

/// How a call shows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ToolCallVariant {
    /// A bordered card, on its own (the default).
    #[default]
    Card,
    /// A quiet trace line among the steps of a reply; a call waiting for approval keeps its card.
    Row,
}

/// A body the host draws in place of the arguments and result.
type BodyFn<'a> = Box<dyn FnOnce(&mut Ui) + 'a>;

/// The reader's denial of a call.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Denial {
    /// The trimmed reason, when they gave one.
    pub reason: Option<String>,
}

/// What a tool call did this frame.
#[derive(Debug)]
pub struct ToolCallResponse {
    /// The trigger button.
    pub trigger: Response,
    /// Whether the body shows.
    pub expanded: bool,
    /// The state the reader asked for this frame.
    pub toggled: Option<bool>,
    /// The reader approved the call.
    pub approved: bool,
    /// The reader denied the call.
    pub denied: Option<Denial>,
    /// The reader always allowed the tool.
    pub always_allowed: bool,
}

/// What a call keeps between frames.
#[derive(Clone, Default)]
struct Kept {
    choice: Choice,
    /// The deny form's reason while the form is open.
    reason: Option<String>,
    /// The card's rect last frame, to tell whether focus is inside it.
    rect: Option<Rect>,
    /// The approval's rect last frame.
    approval: Option<Rect>,
    /// Move focus to Deny next frame.
    focus_deny: bool,
    /// Move focus into the reason field next frame.
    focus_reason: bool,
    /// The approval was pending last frame, holding focus.
    held: bool,
    /// Focus was inside the card at the end of last frame.
    focus_inside: bool,
}

/// One tool call: a disclosure whose trigger shows the call's status glyph, label, target,
/// status, duration and badge, over a body with its arguments and result as copyable JSON, or
/// the host's own body; then the approval when the call asks for it (RC-CHAT-TOOL-CALL).
/// Decisions are the host's: the response reports Approve, Deny and Always allow, and the host
/// records the decision in the call's data.
#[must_use = "show it with `.show(ui)`"]
pub struct ChatToolCall<'a> {
    data: &'a ToolCallData,
    variant: ToolCallVariant,
    glyph: Option<Glyph>,
    animates_glyph: bool,
    choice: Option<&'a mut Option<bool>>,
    default_expanded: Option<bool>,
    approve: bool,
    deny: bool,
    always: bool,
    body: Option<BodyFn<'a>>,
}

impl<'a> ChatToolCall<'a> {
    /// The call `data`.
    pub fn new(data: &'a ToolCallData) -> Self {
        Self {
            data,
            variant: ToolCallVariant::Card,
            glyph: None,
            animates_glyph: true,
            choice: None,
            default_expanded: None,
            approve: false,
            deny: false,
            always: false,
            body: None,
        }
    }

    setters! {
        /// A card (the default) or a row among steps.
        variant(variant: ToolCallVariant) = variant;
        /// The tool's own glyph, shown once the call succeeded.
        glyph(glyph: Option<Glyph>) = glyph;
        /// Unless false, a running call shows its kind's animated glyph in place of the spinner, as ui-components' `animatesGlyph` (RC-GLYPH-3.4).
        animates_glyph(animates: bool) = animates;
        /// Holds the reader's choice: `None` follows the status, the reader's presses write it.
        expanded(choice: &'a mut Option<bool>) => choice = Some(choice);
        /// Starts open or closed whatever the status, until the reader toggles it.
        default_expanded(expanded: bool) = Some(expanded);
        /// Offers Approve while the approval waits.
        approvable(approve: bool) => approve = approve;
        /// Offers Deny, with an optional reason, while the approval waits.
        deniable(deny: bool) => deny = deny;
        /// Offers Always allow while the approval waits.
        always_allowable(always: bool) => always = always;
        /// Draws the body in place of the arguments and result, such as a forecast card for a
        /// weather tool.
        body(body: impl FnOnce(&mut Ui) + 'a) = Some(Box::new(body));
    }

    /// Draws the call.
    pub fn show(self, ui: &mut Ui) -> ToolCallResponse {
        crate::common::upright(ui, |ui| self.show_upright(ui))
    }

    /// [`Self::show`] in a layout that runs down from the top left.
    fn show_upright(self, ui: &mut Ui) -> ToolCallResponse {
        let theme = Theme::of(ui);
        let tokens = theme.tokens;
        let data = self.data;
        let id = ui.make_persistent_id(("chat-tool-call", &data.id));
        let mut kept: Kept = memory::load(ui.ctx(), id).unwrap_or_default();
        let mut own = kept.choice;
        let choice = own.follow(self.choice, self.default_expanded);
        let pending = data.approval_pending();
        let ctx = ui.ctx().clone();
        // egui drops focus on Escape before the pass: read it against last frame's focus too.
        let focus_in_card = kept.focus_inside || focus_within(&ctx, kept.rect);
        let mut keys = approval::Keys::default();
        if pending && focus_in_card {
            keys = approval::Keys::read(ui, id, self.approve, self.deny, kept.reason.is_some());
        }
        if !pending {
            kept.reason = None;
        }
        let row = self.variant == ToolCallVariant::Row
            && data.status != ToolCallStatus::ApprovalRequested;
        let mut open = choice.unwrap_or(data.status == ToolCallStatus::ApprovalRequested);
        let before = open;
        let label = data.display_label();
        let name = accessible_name(data, &label);
        let frame = if row {
            Frame::new()
        } else {
            let border = if data.status == ToolCallStatus::ApprovalRequested {
                tokens.warning.color()
            } else {
                theme.border()
            };
            // .ui-chat-tool-call { border; radius; background: surface; max-width: 560px }
            Frame::new()
                .stroke(Stroke::new(1.0, border))
                .corner_radius(rusty_theme::radius(tokens.radius))
                .fill(theme.surface())
        };
        let mut out = ToolCallResponse {
            trigger: ui.interact(Rect::NOTHING, id.with("none"), Sense::hover()),
            expanded: false,
            toggled: None,
            approved: false,
            denied: None,
            always_allowed: false,
        };
        // A call may ask without telling more about its approval.
        let untold = ToolApproval::default();
        let approval = data.approval.as_ref().unwrap_or(&untold);
        let shown = ui.push_id(id, |ui| {
            if !row {
                ui.set_max_width(ui.available_width().min(560.0));
            }
            frame.show(ui, |ui| {
                if !row {
                    ui.set_width(ui.available_width());
                }
                ui.spacing_mut().item_spacing.y = 0.0;
                let trigger = trigger(
                    ui,
                    data,
                    &label,
                    &name,
                    open,
                    row,
                    self.glyph,
                    self.animates_glyph,
                );
                if trigger.clicked() {
                    open = !open;
                }
                out.trigger = trigger;
                if open {
                    body::show(ui, data, row, self.body);
                }
                if pending || approval.decision.is_some() {
                    let actions = approval::Actions {
                        approve: self.approve,
                        deny: self.deny,
                        always: self.always,
                    };
                    // The approval keeps its own colors inside a muted trace panel.
                    ui.visuals_mut().override_text_color = None;
                    let held = kept.held && focus_within(&ctx, kept.approval);
                    let shown = approval::show(
                        ui, id, data, &label, approval, actions, &mut kept, keys, held,
                    );
                    out.approved = shown.approved;
                    out.denied = shown.denied;
                    out.always_allowed = shown.always;
                    kept.approval = Some(shown.rect);
                    kept.held = pending || held;
                } else {
                    kept.approval = None;
                    kept.held = false;
                }
            })
        });
        kept.rect = Some(shown.inner.response.rect);
        kept.focus_inside = focus_within(&ctx, kept.rect);
        let toggled = (open != before).then_some(open);
        if let Some(open) = toggled {
            *choice = Some(open);
        }
        kept.choice = own;
        let busy = data.status == ToolCallStatus::Running;
        let expanded = open;
        accesskit_node(ui.ctx(), out.trigger.id, &mut |node| {
            node.set_expanded(expanded);
        });
        if busy {
            accesskit_node(
                ui.ctx(),
                out.trigger.id,
                &mut egui::accesskit::Node::set_busy,
            );
        }
        memory::store(ui.ctx(), id, kept);
        out.expanded = open;
        out.toggled = toggled;
        out
    }
}

/// The trigger's accessible name: the label, the target, the status, the long duration and the
/// badge.
fn accessible_name(data: &ToolCallData, label: &str) -> String {
    let mut name = label.to_owned();
    let mut add = |part: &str| {
        name.push(' ');
        name.push_str(part);
    };
    if let Some(target) = data.target.as_deref().filter(|target| !target.is_empty()) {
        add(target);
    }
    add(strings::tool_call_status(data.status.key()));
    if let Some(duration) = data.duration_ms {
        add(&duration_long(duration));
    }
    if data
        .approval
        .as_ref()
        .is_some_and(|approval| approval.auto_approved)
    {
        add(strings::TOOL_CALL_AUTO_APPROVED);
    }
    name
}

/// The status glyph's look: a glyph or the spinner, in a color.
enum StatusMark {
    Glyph(Glyph),
    Letter(char),
    Spinner,
    Animated(AnimatedGlyph),
    /// The first frame of an animated glyph: a succeeded call's kind glyph (RC-GLYPH-3.5).
    Still(AnimatedGlyph),
}

fn status_mark(data: &ToolCallData, glyph: Option<Glyph>, animates: bool) -> StatusMark {
    match data.status {
        ToolCallStatus::Pending => StatusMark::Glyph(Glyph::Clock),
        ToolCallStatus::Running if animates => StatusMark::Animated(data.kind.animated_glyph()),
        ToolCallStatus::Running => StatusMark::Spinner,
        ToolCallStatus::ApprovalRequested => StatusMark::Glyph(Glyph::HandRaised),
        ToolCallStatus::Failed => StatusMark::Glyph(Glyph::ExclamationCircle),
        ToolCallStatus::Denied => StatusMark::Glyph(Glyph::NoSymbol),
        ToolCallStatus::Cancelled => StatusMark::Glyph(Glyph::XCircle),
        ToolCallStatus::Succeeded => match (glyph, data.kind) {
            (Some(glyph), _) => StatusMark::Glyph(glyph),
            (None, ChatToolKind::Other) => {
                let from = data.source.as_deref().unwrap_or(&data.name);
                from.chars()
                    .find(|ch| ch.is_alphanumeric())
                    .map_or(StatusMark::Still(AnimatedGlyph::Wrench), |ch| {
                        StatusMark::Letter(ch.to_uppercase().next().unwrap_or(ch))
                    })
            }
            (None, kind) => StatusMark::Still(kind.animated_glyph()),
        },
    }
}

/// Paints the status mark in `rect`.
fn paint_mark(ui: &Ui, mark: &StatusMark, rect: Rect, color: Color32) {
    match mark {
        StatusMark::Glyph(glyph) => glyph.paint(ui.painter(), rect, color),
        StatusMark::Animated(glyph) => glyph.paint(ui, rect, color),
        StatusMark::Still(glyph) => glyph.paint_still(ui.painter(), rect, color),
        StatusMark::Spinner => Spinner::new()
            .size(rect.width())
            .color(color)
            .paint(ui, rect),
        StatusMark::Letter(letter) => {
            // A letter in a rounded outline box on the glyphs' 24 by 24 view box:
            // <rect x=3.75 y=3.75 width=16.5 rx=4 stroke-width=1.5/> and the letter at 13 units.
            let unit = rect.width() / 24.0;
            let boxed = Rect::from_min_size(
                rect.min + Vec2::splat(3.75 * unit),
                Vec2::splat(16.5 * unit),
            );
            ui.painter().rect_stroke(
                boxed,
                CornerRadius::same(rusty_theme::radius(4.0 * unit).nw),
                Stroke::new(1.5 * unit, color),
                egui::StrokeKind::Middle,
            );
            let theme = Theme::of(ui);
            ui.painter().text(
                boxed.center(),
                Align2::CENTER_CENTER,
                letter.to_string(),
                theme.font(13.0 * unit, Weight::Strong),
                color,
            );
        }
    }
}

/// The color of a trigger's label.
fn trigger_color(theme: &Theme, status: ToolCallStatus, row: bool, hovered: bool) -> Color32 {
    if row {
        return if hovered { theme.text() } else { theme.muted() };
    }
    // `.ui-trace__line { color: var(--ref-muted) }`; the step under way and a failed one read in
    // the card's own color.
    match status {
        ToolCallStatus::Running | ToolCallStatus::Failed => theme.text(),
        ToolCallStatus::Pending
        | ToolCallStatus::ApprovalRequested
        | ToolCallStatus::Succeeded
        | ToolCallStatus::Denied
        | ToolCallStatus::Cancelled => theme.muted(),
    }
}

/// The trigger: in a card the chevron, the status glyph and the summary over 6 by 10 px of
/// padding, hovered with a fill; in a row the glyph, the summary and a small chevron after it,
/// muted until hovered.
#[expect(
    clippy::too_many_arguments,
    reason = "a drawing step of one pass, split out for length: its arguments are that pass's state, not an API"
)]
fn trigger(
    ui: &mut Ui,
    data: &ToolCallData,
    label: &str,
    name: &str,
    open: bool,
    row: bool,
    glyph: Option<Glyph>,
    animates: bool,
) -> Response {
    let theme = Theme::of(ui);
    let tokens = theme.tokens;
    let id = ui.scope_id().with("trigger");
    let hovered = ui.ctx().read_response(id).is_some_and(|r| r.hovered());
    let text_color = trigger_color(&theme, data.status, row, hovered);
    // A card's trigger is a disclosure's heading: the page's size, strong.
    let (size, label_weight, gap_before) = if row {
        (tokens.font_size_sm, Weight::Regular, 0.0)
    } else {
        // `.ui-chat-tool-call__summary > * + * { margin-inline-start: 4px }`, beside the space.
        (tokens.font_size, Weight::Strong, 4.0)
    };
    let quiet = theme.font(tokens.font_size_sm, Weight::Medium);
    let finished = matches!(
        data.status,
        ToolCallStatus::Succeeded | ToolCallStatus::Failed
    );
    let mut job = LayoutJob::default();
    let append = |job: &mut LayoutJob, text: &str, font: FontId, color: Color32| {
        if !job.text.is_empty() {
            job.append(
                " ",
                gap_before,
                egui::TextFormat::simple(font.clone(), color),
            );
        }
        job.append(text, 0.0, egui::TextFormat::simple(font, color));
    };
    append(&mut job, label, theme.font(size, label_weight), text_color);
    if let Some(target) = data.target.as_deref().filter(|target| !target.is_empty()) {
        append(
            &mut job,
            target,
            theme.font(size, Weight::Regular),
            text_color,
        );
    }
    if !(row && finished) {
        append(
            &mut job,
            strings::tool_call_status(data.status.key()),
            quiet.clone(),
            theme.muted(),
        );
        if let Some(ms) = data.duration_ms {
            append(&mut job, &duration_short(ms), quiet, theme.muted());
        }
    }
    let (pad, glyph_size, indicator, gap) = if row {
        // .ui-disclosure__trigger { padding: 2px 4px } in a row, the indicator small after it
        (vec2(4.0, 2.0), 16.0, tokens.icon_size_sm, 6.0)
    } else {
        // .ui-chat-tool-call__heading .ui-disclosure__trigger { padding: 6px 10px }
        (vec2(10.0, 6.0), 16.0, 16.0, 6.0)
    };
    let full = ui.available_width();
    let lead = if row {
        glyph_size + gap
    } else {
        indicator + gap + glyph_size + 8.0
    };
    let tail = if row { 4.0 + indicator } else { 0.0 };
    job.wrap.max_width = (full - pad.x * 2.0 - lead - tail).max(20.0);
    let galley = ui.fonts_mut(|fonts| fonts.layout_job(job));
    let auto = data
        .approval
        .as_ref()
        .is_some_and(|approval| approval.auto_approved);
    let line = ui.fonts_mut(|fonts| fonts.row_height(&theme.font(size, Weight::Regular)));
    let badge_width = if auto { 96.0 } else { 0.0 };
    let summary = galley.size() + vec2(badge_width, 0.0);
    let height = summary.y.max(line).max(glyph_size) + pad.y * 2.0;
    let width = if row {
        (pad.x * 2.0 + lead + summary.x + tail).min(full + 4.0)
    } else {
        full
    };
    let origin = ui.cursor().min - if row { vec2(4.0, 0.0) } else { Vec2::ZERO };
    let rect = Rect::from_min_size(origin, vec2(width, height));
    let response = crate::common::press::button(ui, rect, id);
    let painter = ui.painter();
    if !row && response.hovered() {
        painter.rect_filled(rect, rusty_theme::radius(tokens.radius_sm), theme.hover());
    }
    let first_line = rect.min.y + pad.y + line / 2.0;
    let mut x = rect.min.x + pad.x;
    let chevron = if open {
        Glyph::ChevronDown
    } else {
        Glyph::ChevronRight
    };
    if !row {
        chevron.paint(
            painter,
            Rect::from_center_size(
                Pos2::new(x + indicator / 2.0, first_line),
                Vec2::splat(indicator),
            ),
            theme.muted(),
        );
        x += indicator + gap;
    }
    let glyph_color = match data.status {
        ToolCallStatus::Running => tokens.accent.color(),
        ToolCallStatus::ApprovalRequested => tokens.warning.color(),
        ToolCallStatus::Succeeded if row => text_color,
        ToolCallStatus::Succeeded => tokens.success.color(),
        ToolCallStatus::Failed | ToolCallStatus::Denied => tokens.danger.color(),
        ToolCallStatus::Pending | ToolCallStatus::Cancelled => theme.muted(),
    };
    let animates = animates && glyph.is_none() && !is_reduced_motion(ui);
    let mark = status_mark(data, glyph, animates);
    paint_mark(
        ui,
        &mark,
        Rect::from_center_size(
            Pos2::new(x + glyph_size / 2.0, first_line),
            Vec2::splat(glyph_size),
        ),
        glyph_color,
    );
    x += glyph_size + if row { gap } else { 8.0 };
    let text_pos = Pos2::new(
        x,
        rect.min.y + pad.y + (line - galley.rows.first().map_or(line, |r| r.height())) / 2.0,
    );
    let last_end = galley.rows.last().map_or(text_pos, |placed| {
        text_pos + vec2(placed.rect().right(), placed.rect().top())
    });
    let galley_width = galley.size().x;
    painter.galley(text_pos, galley, text_color);
    if auto {
        let badge_at = Rect::from_min_size(last_end + vec2(4.0, 0.0), vec2(96.0, line));
        let mut badge_ui = ui.new_child(egui::UiBuilder::new().max_rect(badge_at));
        badge_ui.add(
            Badge::new(strings::TOOL_CALL_AUTO_APPROVED)
                .size(Size::Sm)
                .tone(Tone::Neutral),
        );
    }
    if row {
        let at = x + galley_width + badge_width + 4.0;
        chevron.paint(
            ui.painter(),
            Rect::from_center_size(
                Pos2::new(at + indicator / 2.0, first_line),
                Vec2::splat(indicator),
            ),
            text_color,
        );
    }
    if focus_visible(&response) {
        let paint = if row {
            paint_focus_halo
        } else {
            paint_focus_inset
        };
        let corner = rusty_theme::radius(tokens.radius_sm);
        paint(ui.painter(), rect, corner, &theme);
    }
    ui.allocate_rect(
        Rect::from_min_max(
            rect.min + if row { vec2(4.0, 0.0) } else { Vec2::ZERO },
            rect.max,
        ),
        Sense::hover(),
    );
    crate::common::access::info_labeled(&response, Role::Button, true, name);
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

#[cfg(test)]
mod glyph_tests {
    use super::*;

    fn running(kind: ChatToolKind) -> ToolCallData {
        ToolCallData {
            kind,
            status: ToolCallStatus::Running,
            ..ToolCallData::new("c1", "tool")
        }
    }

    // RC-GLYPH-3.4: a running call shows its kind's animated glyph (an edit the document), still
    // calls the spinner.
    #[test]
    fn running_calls_show_their_kind_animated_glyph() {
        let animated = |kind, animates| match status_mark(&running(kind), None, animates) {
            StatusMark::Animated(glyph) => Some(glyph),
            StatusMark::Glyph(_)
            | StatusMark::Letter(_)
            | StatusMark::Spinner
            | StatusMark::Still(_) => None,
        };
        assert_eq!(
            animated(ChatToolKind::Read, true),
            Some(AnimatedGlyph::Book)
        );
        assert_eq!(
            animated(ChatToolKind::Command, true),
            Some(AnimatedGlyph::Terminal)
        );
        assert_eq!(
            animated(ChatToolKind::Search, true),
            Some(AnimatedGlyph::Search)
        );
        assert_eq!(
            animated(ChatToolKind::Fetch, true),
            Some(AnimatedGlyph::Globe)
        );
        assert_eq!(
            animated(ChatToolKind::Other, true),
            Some(AnimatedGlyph::Wrench)
        );
        assert_eq!(
            animated(ChatToolKind::Edit, true),
            Some(AnimatedGlyph::FileText)
        );
        assert_eq!(animated(ChatToolKind::Search, false), None);
    }

    // RC-GLYPH-3.5, RC-CHAT-TOOL-CALL-1.7: a succeeded call shows the first frame of its kind's
    // animated glyph (the document for an edit too); the tool's own glyph and a letter still win.
    #[test]
    fn succeeded_calls_show_their_kind_first_frame() {
        let succeeded = |kind| ToolCallData {
            status: ToolCallStatus::Succeeded,
            ..running(kind)
        };
        let still = |data: &ToolCallData, glyph| match status_mark(data, glyph, true) {
            StatusMark::Still(glyph) => Some(glyph),
            StatusMark::Glyph(_)
            | StatusMark::Letter(_)
            | StatusMark::Spinner
            | StatusMark::Animated(_) => None,
        };
        for kind in [
            ChatToolKind::Read,
            ChatToolKind::Edit,
            ChatToolKind::Command,
            ChatToolKind::Search,
            ChatToolKind::Fetch,
        ] {
            assert_eq!(still(&succeeded(kind), None), Some(kind.animated_glyph()));
        }
        assert_eq!(
            still(&succeeded(ChatToolKind::Edit), None),
            Some(AnimatedGlyph::FileText)
        );
        assert_eq!(
            still(&succeeded(ChatToolKind::Read), Some(Glyph::Sparkles)),
            None
        );
        assert!(matches!(
            status_mark(&succeeded(ChatToolKind::Other), None, true),
            StatusMark::Letter('T')
        ));
        let nameless = ToolCallData {
            kind: ChatToolKind::Other,
            status: ToolCallStatus::Succeeded,
            ..ToolCallData::new("c1", "--")
        };
        assert_eq!(still(&nameless, None), Some(AnimatedGlyph::Wrench));
    }
}
