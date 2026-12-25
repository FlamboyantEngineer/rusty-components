//! Merge view: the three-way merge of two texts that changed a common base, our side, the base
//! and their side level with each other over a result pane where each conflict offers take
//! actions and an editable result (`specs/MERGE-VIEW.md`, after ui-components' `MergeView`).

mod blocks;

use std::{collections::HashMap, hash::Hash, sync::Arc};

use egui::{
    Align, CornerRadius, FontId, Id, IdSalt, Layout, Margin, Rangef, Rect, Response, Sense, Stroke,
    StrokeKind, Ui, UiBuilder, WidgetInfo, accesskit::Role, pos2, text::LayoutJob, vec2,
};
use rusty_theme::{Size, Theme, Weight};

pub use blocks::{ConflictMarkers, MergeConflictResolution, MergeViewResult, merge_view_result};

use crate::common::access::accesskit_node;
use crate::common::reveal::RevealingScroll as _;
use crate::common::{access::Describe as _, setters};
use crate::{
    Button, MergeChunkKind, Textarea, Variant,
    common::memory::{self, memo},
    comparison::{
        Line, Metrics, Pane, ROW, Step, change_navigation, code_line, header_strip, paint_filler,
    },
    merge_three_way, strings,
};
use blocks::{
    LineChange, MergeBlock, MergeLine, clean_lines, conflict_text, merge_blocks, merge_result,
};

/// What [`MergeView::show`] reports.
#[derive(Debug)]
pub struct MergeViewResponse {
    /// The view.
    pub response: Response,
    /// The merge after a take action or an edit this frame (`onChange`).
    pub changed: Option<MergeViewResult>,
    /// How many conflicts are unresolved.
    pub unresolved: usize,
    /// The current conflict, numbered from 0.
    pub current: Option<usize>,
}

/// The three-way merge of two texts, as ui-components' `MergeView` (RC-MERGE-VIEW).
#[must_use = "show it with `.show(ui)`"]
pub struct MergeView<'a> {
    id_salt: IdSalt,
    base: &'a str,
    ours: &'a str,
    theirs: &'a str,
    titles: [String; 3],
    show_base: bool,
    label: Option<String>,
    resolutions: Option<&'a mut Vec<MergeConflictResolution>>,
}

/// What a view keeps between frames, in temp memory.
#[derive(Clone, Default)]
struct Memory {
    key: u64,
    resolutions: Vec<MergeConflictResolution>,
    current: Option<usize>,
    /// A conflict whose editor takes focus once drawn.
    focus: Option<usize>,
    /// Each pane's widest line, for scrolling sideways.
    widths: [f32; 3],
    /// Where each chunk starts in the sides and in the result, last frame.
    side_tops: Vec<f32>,
    result_tops: Vec<f32>,
    /// The result pane's width when `result_tops` was measured.
    result_width: f32,
    /// The conflicts whose resolution the host changed since last frame: they are drawn to
    /// measure them again.
    changed: Vec<usize>,
    /// The buttons and editors of the conflicts drawn last frame, with their conflict.
    controls: Vec<(Id, usize)>,
    /// The scroll offsets last frame, and one to apply this frame.
    offsets: [f32; 2],
    /// The offsets the panes had after the last sync.
    synced: [f32; 2],
    apply: [Option<f32>; 2],
    /// The pane that moves, which the other one follows until it rests.
    leader: Option<Leader>,
    /// How wide the take actions of a conflict are, to stand at the end of its line.
    takes: f32,
    /// The navigation's width last frame, to lay it out from the right.
    navigation: f32,
}

/// The pane the reader scrolls, or that glides to what took the focus.
#[derive(Clone, Copy)]
enum Leader {
    Sides,
    Result,
}

impl Memory {
    fn unresolved(&self) -> usize {
        self.resolutions
            .iter()
            .filter(|resolution| **resolution == MergeConflictResolution::Unresolved)
            .count()
    }
}

impl<'a> MergeView<'a> {
    /// Merges `ours` and `theirs`, which both changed `base`.
    pub fn new(
        id_salt: impl Hash + std::fmt::Debug,
        base: &'a str,
        ours: &'a str,
        theirs: &'a str,
    ) -> Self {
        Self {
            id_salt: IdSalt::new(id_salt),
            base,
            ours,
            theirs,
            titles: [
                strings::MERGE_VIEW_OURS.to_owned(),
                strings::MERGE_VIEW_BASE.to_owned(),
                strings::MERGE_VIEW_THEIRS.to_owned(),
            ],
            show_base: true,
            label: None,
            resolutions: None,
        }
    }

    /// The sides' titles; "Ours", "Base" and "Theirs" by default (RC-MERGE-VIEW-1.1).
    pub fn titles(
        mut self,
        ours: impl Into<String>,
        base: impl Into<String>,
        theirs: impl Into<String>,
    ) -> Self {
        self.titles = [ours.into(), base.into(), theirs.into()];
        self
    }

    setters! {
        /// Draws the base between the sides; on by default (RC-MERGE-VIEW-1.1).
        show_base(show: bool) = show;
        /// Names the view's group.
        label(label: impl Into<String>) = Some(label.into());
        /// Holds each conflict's resolution in order (`resolutions`): a missing one is unresolved,
        /// an extra one ignored (RC-MERGE-VIEW-2.6).
        resolutions(resolutions: &'a mut Vec<MergeConflictResolution>) = Some(resolutions);
    }

    fn markers(&self) -> ConflictMarkers {
        ConflictMarkers {
            ours: self.titles[0].clone(),
            theirs: self.titles[2].clone(),
        }
    }

    /// Draws the view.
    pub fn show(self, ui: &mut Ui) -> MergeViewResponse {
        crate::common::upright(ui, |ui| self.show_upright(ui))
    }

    /// [`Self::show`] in a layout that runs down from the top left.
    fn show_upright(mut self, ui: &mut Ui) -> MergeViewResponse {
        let theme = Theme::of(ui);
        let tokens = theme.tokens;
        let id = ui.make_persistent_id(("rusty-merge-view", &self.id_salt));
        let (mut memory, blocks) = self.load(ui, id);
        let conflicts = count_conflicts(&blocks);
        if let Some(held) = self.resolutions.as_deref() {
            let resolutions: Vec<MergeConflictResolution> = (0..conflicts)
                .map(|at| held.get(at).cloned().unwrap_or_default())
                .collect();
            let changes = resolutions.iter().zip(&memory.resolutions).enumerate();
            memory.changed = changes
                .filter(|(_, (now, before))| now != before)
                .map(|(at, _)| at)
                .collect();
            memory.resolutions = resolutions;
        }
        let mut changed = false;
        let members = crate::common::access::Members::of(ui);
        let root = egui::Frame::new()
            .fill(theme.canvas())
            .stroke(Stroke::new(1.0, theme.border()))
            .corner_radius(rusty_theme::radius(tokens.radius))
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
                ui.set_width(ui.available_width());
                Self::header(ui, &theme, &mut memory, conflicts);
                self.sides(ui, &theme, id, &blocks, &mut memory);
                changed = self.result(ui, &theme, id, &blocks, &mut memory, conflicts);
            });
        Self::sync_scroll(ui, &mut memory);
        let response = root.response;
        let group = ui.interact(response.rect, id.with("group"), Sense::hover());
        let label = self.label.clone().unwrap_or_default();
        group.describe(&|| WidgetInfo::labeled(Role::Group, true, &label));
        members.join(&group);
        let markers = self.markers();
        let result = changed.then(|| {
            merge_result(
                &blocks,
                &memory.resolutions,
                &markers,
                [self.base, self.ours, self.theirs],
            )
        });
        if changed && let Some(held) = self.resolutions.as_deref_mut() {
            held.clone_from(&memory.resolutions);
        }
        let unresolved = memory.unresolved();
        let current = memory.current;
        memory::store(ui.ctx(), id, memory);
        MergeViewResponse {
            response,
            changed: result,
            unresolved,
            current,
        }
    }

    /// The merge of these texts, from the shared memo, and the memory for them: last frame's, or
    /// a fresh one when a text changed, every conflict unresolved and the current conflict reset
    /// (RC-MERGE-VIEW-2.5, 3.2).
    fn load(&self, ui: &Ui, id: Id) -> (Memory, Arc<Vec<MergeBlock>>) {
        let key = egui::util::hash((self.base, self.ours, self.theirs));
        let blocks = memo(ui.ctx(), id.with("merge"), &key, || {
            Arc::new(merge_blocks(merge_three_way(
                self.base,
                self.ours,
                self.theirs,
            )))
        });
        let memory: Option<Memory> = memory::load(ui.ctx(), id);
        let memory = match memory {
            Some(memory) if memory.key == key && memory.key != 0 => memory,
            last => {
                let conflicts = count_conflicts(&blocks);
                Memory {
                    key,
                    resolutions: vec![MergeConflictResolution::Unresolved; conflicts],
                    navigation: last.map_or(64.0, |last| last.navigation),
                    ..Memory::default()
                }
            }
        };
        (memory, blocks)
    }

    /// `.ui-merge-view__header`: the count of unresolved conflicts and the navigation
    /// (RC-MERGE-VIEW-3.1, 3.2).
    fn header(ui: &mut Ui, theme: &Theme, memory: &mut Memory, conflicts: usize) {
        let tokens = theme.tokens;
        header_strip(ui, theme, |ui| {
            let text = strings::merge_view_conflict_count(memory.unresolved(), conflicts);
            let galley = ui.painter().layout_no_wrap(
                text.clone(),
                theme.font(tokens.font_size_md, Weight::Strong),
                theme.text(),
            );
            let height = Size::Sm.control_height(tokens);
            let (rect, status) =
                ui.allocate_exact_size(vec2(galley.size().x, height), Sense::hover());
            ui.painter().galley(
                pos2(rect.left(), rect.center().y - galley.size().y / 2.0),
                galley,
                theme.text(),
            );
            status.describe(&|| WidgetInfo::labeled(Role::Status, true, &text));
            accesskit_node(ui.ctx(), status.id, &mut |node| {
                node.set_live(egui::accesskit::Live::Polite);
                node.set_label(text.clone());
            });
            let previous = memory.current.and_then(|current| current.checked_sub(1));
            let next = memory.current.map_or(0, |current| current + 1);
            let next = (next < conflicts).then_some(next);
            let target = match change_navigation(
                ui,
                [
                    strings::MERGE_VIEW_PREVIOUS_CONFLICT,
                    strings::MERGE_VIEW_NEXT_CONFLICT,
                ],
                [previous.is_some(), next.is_some()],
                &mut memory.navigation,
                8.0,
                true,
            ) {
                Some(Step::Previous) => previous,
                Some(Step::Next) => next,
                None => None,
            };
            if let Some(target) = target {
                memory.current = Some(target);
                memory.focus = Some(target);
            }
        });
    }

    /// `.ui-merge-view__sides`: the input panes, level row by row in one vertical scroller, each
    /// scrolling sideways on its own (RC-MERGE-VIEW-1.1 to 1.3, 4.1).
    fn sides(
        &self,
        ui: &mut Ui,
        theme: &Theme,
        id: Id,
        blocks: &[MergeBlock],
        memory: &mut Memory,
    ) {
        let shown: Vec<usize> = if self.show_base {
            vec![0, 1, 2]
        } else {
            vec![0, 2]
        };
        let width = ui.available_width();
        let left = ui.max_rect().left();
        let pane_width = (width - (shown.len() - 1) as f32) / shown.len() as f32;
        let x_of = |at: usize| left + at as f32 * (pane_width + 1.0);
        let sides = shown.iter().enumerate();
        let title_row = title_row(
            ui,
            theme,
            sides.map(|(at, side)| (x_of(at), self.titles.get(*side).map_or("", String::as_str))),
        );
        let border = Stroke::new(1.0, theme.border());
        let mut scroll = egui::ScrollArea::vertical()
            .id_salt(id.with("sides"))
            .max_height(240.0)
            .auto_shrink([false, true]);
        if let Some(offset) = memory.apply[0].take() {
            crate::scroll_region::land_jump(ui);
            scroll = scroll.vertical_scroll_offset(offset);
        }
        let output = scroll.show_revealing(ui, |ui| {
            ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
            let visible = ui.clip_rect();
            let top = ui.cursor().min.y;
            let mut panes = Vec::new();
            for (at, side) in shown.iter().enumerate() {
                let rect =
                    Rect::from_x_y_ranges(x_of(at)..=x_of(at) + pane_width, visible.y_range());
                let last = blocks
                    .iter()
                    .rev()
                    .find_map(|block| block.lines.get(*side)?.last())
                    .map_or(0, |line| line.number);
                let metrics = Metrics::new(ui, theme, last);
                let title = self.titles.get(*side).map_or("", String::as_str);
                let drawn = memory.widths.get(*side).copied().unwrap_or_default();
                let pane_id = id.with(("pane", *side));
                let pane = Pane::show(ui, pane_id, title, rect, (&metrics, 1), drawn);
                panes.push((*side, metrics, pane));
            }
            memory.side_tops.clear();
            for block in blocks {
                memory.side_tops.push(ui.cursor().min.y - top);
                let height = block.rows as f32 * ROW;
                let (rect, _) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
                let current = block.conflict.is_some() && block.conflict == memory.current;
                for (side, metrics, pane) in &panes {
                    let lines = block.lines.get(*side).map_or(&[][..], Vec::as_slice);
                    let cells = Rect::from_x_y_ranges(pane.rect.x_range(), rect.y_range());
                    let ids = id.with(("lines", *side));
                    let drawn = paint_chunk(ui, theme, metrics, pane, (cells, ids), lines, current);
                    if let Some(width) = memory.widths.get_mut(*side) {
                        *width = width.max(drawn);
                    }
                }
            }
            memory.side_tops.push(ui.cursor().min.y - top);
            let bottom = ui.cursor().min.y;
            for (at, (_, _, pane)) in panes.iter().enumerate() {
                if at > 0 {
                    ui.painter()
                        .vline(pane.rect.left() - 0.5, top..=bottom, border);
                }
                pane.finish(ui, theme, Rangef::new(top, bottom));
            }
        });
        memory.offsets[0] = output.state.clamped_offset().y;
        for (at, _) in shown.iter().enumerate().skip(1) {
            ui.painter()
                .vline(x_of(at) - 0.5, title_row.y_range(), border);
        }
        let rule = output.inner_rect;
        ui.painter().hline(rule.x_range(), rule.bottom(), border);
    }

    /// The result pane: clean chunks' lines and each conflict's block with its take actions and
    /// editor (RC-MERGE-VIEW-2). Answers whether a resolution changed.
    fn result(
        &self,
        ui: &mut Ui,
        theme: &Theme,
        id: Id,
        blocks: &[MergeBlock],
        memory: &mut Memory,
        conflicts: usize,
    ) -> bool {
        let tokens = theme.tokens;
        let left = ui.max_rect().left();
        title_row(
            ui,
            theme,
            std::iter::once((left, strings::MERGE_VIEW_RESULT)),
        );
        let font = theme.mono(tokens.font_size_sm);
        let markers = self.markers();
        let mut changed = false;
        let mut scroll = egui::ScrollArea::vertical()
            .id_salt(id.with("result"))
            .max_height(320.0)
            .auto_shrink([false, true]);
        if let Some(offset) = memory.apply[1].take() {
            crate::scroll_region::land_jump(ui);
            scroll = scroll.vertical_scroll_offset(offset);
        }
        let output = scroll.show_revealing(ui, |ui| {
            ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
            let top = ui.cursor().min.y;
            // `.ui-merge-view__blocks { padding: 4px 0 }`.
            ui.add_space(4.0);
            let width = ui.available_width();
            let left_out = conflicts_out_of_view(ui, blocks, memory, top, width);
            memory.result_tops.clear();
            memory.result_width = width;
            memory.changed.clear();
            memory.controls.clear();
            for (at, block) in blocks.iter().enumerate() {
                memory.result_tops.push(ui.cursor().min.y - top);
                match (block.conflict, left_out.get(&at)) {
                    (None, _) => clean_block(ui, theme, &font, block),
                    (Some(_), Some(height)) => {
                        ui.allocate_exact_size(vec2(width, *height), Sense::hover());
                    }
                    (Some(conflict), None) => {
                        // Its controls keep their ids, and so the focus, whatever is drawn before.
                        let block_id = id.with(("conflict", conflict));
                        let scope = egui::UiBuilder::new().scope_id(block_id);
                        let shown = ui.scope_builder(scope, |ui| {
                            self.conflict_block(
                                ui, theme, block, conflict, conflicts, memory, &markers,
                            )
                        });
                        changed |= shown.inner;
                    }
                }
            }
            memory.result_tops.push(ui.cursor().min.y - top);
            ui.add_space(4.0);
        });
        memory.offsets[1] = output.state.clamped_offset().y;
        changed
    }

    /// `.ui-merge-view__block[data-kind='conflict']`: its title and state, the take actions and
    /// the editor of its result (RC-MERGE-VIEW-2.2 to 2.4). Answers whether it changed.
    #[expect(
        clippy::too_many_arguments,
        reason = "a drawing step of one pass, split out for length: its arguments are that pass's state, not an API"
    )]
    fn conflict_block(
        &self,
        ui: &mut Ui,
        theme: &Theme,
        block: &MergeBlock,
        conflict: usize,
        conflicts: usize,
        memory: &mut Memory,
        markers: &ConflictMarkers,
    ) -> bool {
        let tokens = theme.tokens;
        let resolution = memory
            .resolutions
            .get(conflict)
            .cloned()
            .unwrap_or(MergeConflictResolution::Unresolved);
        let resolved = resolution != MergeConflictResolution::Unresolved;
        let tone = if resolved {
            tokens.success.color()
        } else {
            tokens.warning.color()
        };
        let tint = if resolved {
            tokens.success.color()
        } else {
            tokens.warning_fill.color()
        };
        let mut changed = None;
        let title = strings::merge_view_conflict(conflict + 1, conflicts);
        let current = memory.current == Some(conflict);
        // `margin: 4px 8px; padding: 6px 8px`, the tone's border over its tint.
        let frame = egui::Frame::new()
            .outer_margin(Margin::symmetric(8, 4))
            .inner_margin(Margin::symmetric(8, 6))
            .stroke(Stroke::new(1.0, tone))
            .corner_radius(rusty_theme::radius(tokens.radius))
            .fill(Theme::mix(theme.canvas(), tint, tokens.tint_subtle));
        let shown = frame.show(ui, |ui| {
            // RC-MERGE-VIEW-2.2: the block is a group named by its title, holding its parts.
            let group_title = title.clone();
            accesskit_node(ui.ctx(), ui.unique_id(), &mut |node| {
                node.set_role(Role::Group);
                node.set_label(group_title.as_str());
            });
            ui.spacing_mut().item_spacing = vec2(8.0, 4.0);
            ui.set_width(ui.available_width());
            ui.horizontal_wrapped(|ui| {
                ui.label(
                    crate::common::rich(
                        theme,
                        &title,
                        theme.font(tokens.font_size_md, Weight::Strong),
                    )
                    .color(theme.text()),
                );
                ui.label(
                    crate::common::rich(
                        theme,
                        if resolved {
                            strings::MERGE_VIEW_RESOLVED
                        } else {
                            strings::MERGE_VIEW_UNRESOLVED
                        },
                        theme.font(tokens.font_size_sm, Weight::Regular),
                    )
                    .color(theme.muted()),
                );
                // `.ui-merge-view__actions { margin-inline-start: auto }`: one group at the end of the
                // line, or of the next one where this one has no room.
                if ui.available_size_before_wrap().x < memory.takes {
                    ui.end_row();
                }
                ui.spacing_mut().item_spacing.x = 4.0;
                let free = ui.available_size_before_wrap().x - memory.takes;
                if memory.takes > 0.0 && free > 1.0 {
                    // A hair less, so that rounding never wraps the last button.
                    ui.add_space(free - 0.1);
                }
                let mut width = -4.0;
                let takes = [
                    (
                        strings::merge_view_take(&self.titles[0]),
                        MergeConflictResolution::Ours,
                    ),
                    (
                        strings::merge_view_take(&self.titles[2]),
                        MergeConflictResolution::Theirs,
                    ),
                    (
                        strings::MERGE_VIEW_TAKE_BOTH.to_owned(),
                        MergeConflictResolution::Both,
                    ),
                    (
                        strings::merge_view_take(&self.titles[1]),
                        MergeConflictResolution::Base,
                    ),
                ];
                for (label, take) in takes {
                    let button = ui.add(
                        Button::new(label)
                            .variant(Variant::Secondary)
                            .size(Size::Sm),
                    );
                    memory.controls.push((button.id, conflict));
                    width += button.rect.width() + 4.0;
                    if button.clicked() {
                        changed = Some(take);
                    }
                }
                if (memory.takes - width).abs() > 0.5 {
                    memory.takes = width;
                    ui.ctx().request_discard("the take actions were measured");
                }
            });
            let mut text = conflict_text(&block.chunk, &resolution, markers);
            let lines = text.lines().count().max(2);
            let editor = ui.add(
                Textarea::new(&mut text)
                    .label(strings::merge_view_conflict_result(conflict + 1))
                    .monospace(true)
                    .rows(lines, None)
                    .size(Size::Sm)
                    .id_salt(("rusty-merge-editor", memory.key, conflict)),
            );
            memory.controls.push((editor.id, conflict));
            if editor.changed() {
                changed = Some(MergeConflictResolution::Edited(text));
            }
            if memory.focus == Some(conflict) {
                if editor.has_focus() {
                    memory.focus = None;
                } else {
                    editor.request_focus();
                    ui.ctx().request_repaint();
                }
                ui.scroll_to_rect(editor.rect, Some(Align::Center));
            }
            if editor.gained_focus() {
                memory.current = Some(conflict);
            }
        });
        let rect = shown.response.rect;
        if current {
            // The current conflict doubles its frame: `box-shadow: 0 0 0 1px` of its tone.
            ui.painter().rect_stroke(
                rect,
                rusty_theme::radius(tokens.radius),
                Stroke::new(1.0, tone),
                StrokeKind::Outside,
            );
        }
        match changed {
            Some(resolution) => {
                if let Some(slot) = memory.resolutions.get_mut(conflict) {
                    *slot = resolution;
                }
                memory.current = Some(conflict);
                true
            }
            None => false,
        }
    }

    /// Keeps the sides and the result at the same chunk: when one pane scrolled, the other goes
    /// to the same place within the same chunk next frame (RC-MERGE-VIEW-1.3).
    fn sync_scroll(ui: &Ui, memory: &mut Memory) {
        let [side, result] = memory.offsets;
        let [side_synced, result_synced] = memory.synced;
        let moved = |offset: f32, synced: f32| (offset - synced).abs() > 0.5;
        let scrolled = (moved(side, side_synced), moved(result, result_synced));
        // Where a pane lands that follows the other is no move of its own: answering it would
        // stop the pane that leads on its way.
        let leader = memory.leader.or(match scrolled {
            (true, false) => Some(Leader::Sides),
            (false, true) => Some(Leader::Result),
            (true, true) | (false, false) => None,
        });
        memory.synced = memory.offsets;
        memory.leader = None;
        match (leader, scrolled) {
            (Some(Leader::Sides), (true, _)) => {
                memory.apply[1] = Some(map_offset(side, &memory.side_tops, &memory.result_tops));
            }
            (Some(Leader::Result), (_, true)) => {
                memory.apply[0] = Some(map_offset(result, &memory.result_tops, &memory.side_tops));
            }
            (Some(_) | None, _) => return,
        }
        memory.leader = leader;
        ui.ctx().request_repaint();
    }
}

/// The conflicts of the result pane, by block, that this pass leaves out, with the height each
/// keeps from the last one (RC-MERGE-VIEW-2.7). Drawn are those in view, the current one, one
/// that holds or takes the focus, the ones beside any of these, so that Tab goes on to them, the
/// first and the last; and all of them while their heights are not known at this width.
fn conflicts_out_of_view(
    ui: &Ui,
    blocks: &[MergeBlock],
    memory: &Memory,
    top: f32,
    width: f32,
) -> HashMap<usize, f32> {
    let known = memory.result_tops.len() == blocks.len() + 1
        && (memory.result_width - width).abs() < f32::EPSILON;
    if !known {
        return HashMap::new();
    }
    let focused = ui.memory(egui::Memory::focused);
    let holder = memory
        .controls
        .iter()
        .find(|(id, _)| Some(*id) == focused)
        .map(|(_, conflict)| *conflict);
    let conflicts: Vec<(usize, f32, bool)> = blocks
        .iter()
        .zip(memory.result_tops.array_windows())
        .enumerate()
        .filter_map(|(at, (block, &[start, end]))| {
            let conflict = block.conflict?;
            let rect = Rect::from_x_y_ranges(ui.max_rect().x_range(), top + start..=top + end);
            let wanted = ui.is_rect_visible(rect)
                || [holder, memory.current, memory.focus].contains(&Some(conflict))
                || memory.changed.contains(&conflict);
            Some((at, end - start, wanted))
        })
        .collect();
    conflicts
        .array_windows()
        .filter(|around| around.iter().all(|(_, _, wanted)| !wanted))
        .map(|&[_, (at, height, _), _]| (at, height))
        .collect()
}

/// The rows of a run of `rows` from `top` down that are in view: only these are laid out.
fn rows_in_view(ui: &Ui, top: f32, rows: usize) -> std::ops::Range<usize> {
    let clip = ui.clip_rect();
    let first = ((clip.top() - top) / ROW).floor().max(0.0) as usize;
    let end = (((clip.bottom() - top) / ROW).ceil().max(0.0) as usize).min(rows);
    first.min(end)..end
}

/// An offset in one pane mapped to the other through the chunks' tops: the same chunk, the same
/// share of it.
fn map_offset(offset: f32, source: &[f32], target: &[f32]) -> f32 {
    let count = source.len().min(target.len());
    let pairs = source.array_windows().zip(target.array_windows());
    for (at, (&[start, end], &[target_start, target_end])) in pairs.enumerate() {
        if offset < end || at + 2 == count {
            let share = if end > start {
                ((offset - start) / (end - start)).clamp(0.0, 1.0)
            } else {
                0.0
            };
            return target_start + share * (target_end - target_start);
        }
    }
    offset
}

/// One side's rows of a chunk over `cells`: its lines, then hatched fillers up to the chunk's
/// rows. Answers the widest line's width.
fn paint_chunk(
    ui: &Ui,
    theme: &Theme,
    metrics: &Metrics,
    pane: &Pane,
    (cells, ids): (Rect, Id),
    lines: &[MergeLine],
    current: bool,
) -> f32 {
    let tokens = theme.tokens;
    let mut widest = 0.0_f32;
    let rows = (cells.height() / ROW).round() as usize;
    for row in rows_in_view(ui, cells.top(), rows) {
        let top = cells.top() + row as f32 * ROW;
        let cell = Rect::from_x_y_ranges(cells.x_range(), top..=top + ROW);
        let Some(line) = lines.get(row) else {
            paint_filler(ui, theme, cell);
            if current {
                ui.painter()
                    .rect_filled(cell, CornerRadius::ZERO, theme.selected());
            }
            continue;
        };
        let (change, marker, fill) = match line.change {
            LineChange::Changed => (
                "changed",
                "\u{2022}",
                Some(theme.tint(tokens.info.color(), tokens.tint_subtle)),
            ),
            LineChange::Conflict => (
                "conflict",
                "!",
                Some(theme.tint(tokens.warning_fill.color(), tokens.tint)),
            ),
            LineChange::Unchanged => ("unchanged", "", None),
        };
        // RC-MERGE-VIEW-4.1: a row reads its change and number, its value the line's text.
        let drawn = Line {
            numbers: &[Some(line.number)],
            marker,
            fill,
            current,
            text: LayoutJob::simple(
                line.text.clone(),
                metrics.font.clone(),
                theme.text(),
                f32::INFINITY,
            ),
            label: &strings::merge_view_line(change, line.number),
            value: &line.text,
            id: ids.with(line.number),
            sense: Sense::hover(),
        };
        let (width, _) = code_line(ui, theme, metrics, pane, cell, drawn);
        widest = widest.max(width);
    }
    widest
}

fn count_conflicts(blocks: &[MergeBlock]) -> usize {
    blocks
        .iter()
        .filter(|block| block.conflict.is_some())
        .count()
}

/// A row of pane titles, each after its pane's left edge, with a rule under them: `padding: 4px
/// 12px`, muted small strong type.
fn title_row<'t>(ui: &mut Ui, theme: &Theme, titles: impl Iterator<Item = (f32, &'t str)>) -> Rect {
    let tokens = theme.tokens;
    let size = vec2(ui.available_width(), tokens.font_size_sm * 1.5 + 8.0);
    let (row, _) = ui.allocate_exact_size(size, Sense::hover());
    let font = theme.font(tokens.font_size_sm, Weight::Strong);
    for (left, title) in titles {
        let galley = ui
            .painter()
            .layout_no_wrap(title.to_owned(), font.clone(), theme.muted());
        let at = pos2(left + 12.0, row.center().y - galley.size().y / 2.0);
        ui.painter()
            .with_clip_rect(row)
            .galley(at, galley, theme.muted());
    }
    let rule = Stroke::new(1.0, theme.border());
    ui.painter().hline(row.x_range(), row.bottom(), rule);
    row
}

/// `.ui-merge-view__block` of a clean chunk: the lines it merges to, tinted when a side changed
/// them (RC-MERGE-VIEW-2.1).
fn clean_block(ui: &mut Ui, theme: &Theme, font: &FontId, block: &MergeBlock) {
    let tokens = theme.tokens;
    let lines = clean_lines(&block.chunk);
    if lines.is_empty() {
        return;
    }
    let width = ui.available_width();
    let (rect, response) =
        ui.allocate_exact_size(vec2(width, lines.len() as f32 * ROW), Sense::hover());
    if !ui.is_rect_visible(rect) {
        return;
    }
    if block.chunk.kind != MergeChunkKind::Unchanged {
        ui.painter().rect_filled(
            rect,
            CornerRadius::ZERO,
            theme.tint(tokens.info.color(), tokens.tint_subtle),
        );
    }
    let mut child = ui.new_child(
        UiBuilder::new()
            .max_rect(rect)
            .layout(Layout::top_down(Align::Min)),
    );
    let painter = child.painter_at(rect);
    let seen = rows_in_view(ui, rect.top(), lines.len());
    for (at, line) in lines.iter().enumerate().take(seen.end).skip(seen.start) {
        let galley = painter.layout_no_wrap(line.clone(), font.clone(), theme.text());
        let top = rect.top() + at as f32 * ROW + (ROW - galley.size().y) / 2.0;
        // `.ui-merge-view__text { padding: 0 12px }`.
        painter.galley(pos2(rect.left() + 12.0, top), galley, theme.text());
    }
    child.set_invisible();
    response.describe(&|| WidgetInfo::labeled(Role::Label, true, lines.join("\n")));
}
