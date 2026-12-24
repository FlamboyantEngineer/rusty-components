//! Merge view: the three-way merge of two texts that changed a common base, our side, the base
//! and their side level with each other over a result pane where each conflict offers take
//! actions and an editable result (`specs/MERGE-VIEW.md`, after ui-components' `MergeView`).

mod blocks;

use std::{collections::HashMap, hash::Hash, sync::Arc};

use egui::{
    Align, CornerRadius, FontId, Id, IdSalt, Layout, Margin, Rect, Response, Sense, Stroke,
    StrokeKind, Ui, UiBuilder, WidgetInfo, accesskit::Role, pos2, vec2,
};
use rusty_theme::{Size, Theme, Weight};

pub use blocks::{ConflictMarkers, MergeConflictResolution, MergeViewResult, merge_view_result};

use crate::{
    Button, MergeChunkKind, Textarea, Variant,
    common::{focus_visible, memory::memo, paint_focus_inset},
    merge_three_way,
    sideways_scroll::{keep_focus, scroll_sideways},
    strings,
    text_diff::{Step, change_navigation, paint_filler},
};
use blocks::{LineChange, MergeBlock, clean_lines, conflict_text, merge_blocks, merge_result};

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
    /// The navigation's width last frame, to lay it out from the right.
    navigation: f32,
}

/// `.ui-merge-view__line > td { height: 20px }`.
const ROW: f32 = 20.0;

/// A side's columns, in screen points.
struct Column {
    side: usize,
    rect: Rect,
    content: f32,
    offset: f32,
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

    /// Draws the base between the sides; on by default (RC-MERGE-VIEW-1.1).
    pub fn show_base(mut self, show: bool) -> Self {
        self.show_base = show;
        self
    }

    /// Names the view's group.
    pub fn label(mut self, label: impl Into<String>) -> Self {
        self.label = Some(label.into());
        self
    }

    /// Holds each conflict's resolution in order (`resolutions`): a missing one is unresolved,
    /// an extra one ignored (RC-MERGE-VIEW-2.6).
    pub fn resolutions(mut self, resolutions: &'a mut Vec<MergeConflictResolution>) -> Self {
        self.resolutions = Some(resolutions);
        self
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
        let conflicts = blocks
            .iter()
            .filter(|block| block.conflict.is_some())
            .count();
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
        group.widget_info(|| WidgetInfo::labeled(Role::Group, true, &label));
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
        let unresolved = memory
            .resolutions
            .iter()
            .filter(|resolution| **resolution == MergeConflictResolution::Unresolved)
            .count();
        let current = memory.current;
        ui.data_mut(|data| data.insert_temp(id, memory));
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
        let memory: Option<Memory> = ui.data(|data| data.get_temp(id));
        let memory = match memory {
            Some(memory) if memory.key == key && memory.key != 0 => memory,
            last => {
                let conflicts = blocks
                    .iter()
                    .filter(|block| block.conflict.is_some())
                    .count();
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
        let header = egui::Frame::new()
            .fill(theme.surface())
            .inner_margin(Margin {
                left: 12,
                right: 4,
                top: 2,
                bottom: 2,
            })
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    let unresolved = memory
                        .resolutions
                        .iter()
                        .filter(|resolution| **resolution == MergeConflictResolution::Unresolved)
                        .count();
                    let text = strings::merge_view_conflict_count(unresolved, conflicts);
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
                    status.widget_info(|| WidgetInfo::labeled(Role::Status, true, &text));
                    ui.ctx().accesskit_node_builder(status.id, |node| {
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
            });
        let rect = header.response.rect;
        ui.painter().hline(
            rect.x_range(),
            rect.bottom(),
            Stroke::new(1.0, theme.border()),
        );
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
        let tokens = theme.tokens;
        let shown: Vec<usize> = if self.show_base {
            vec![0, 1, 2]
        } else {
            vec![0, 2]
        };
        let width = ui.available_width();
        let left = ui.max_rect().left();
        let pane_width = (width - (shown.len() - 1) as f32) / shown.len() as f32;
        let x_of = |at: usize| left + at as f32 * (pane_width + 1.0);
        // Titles: `padding: 4px 12px`, muted small strong type, a rule under them.
        let title_font = theme.font(tokens.font_size_sm, Weight::Strong);
        let title_height = tokens.font_size_sm * 1.5 + 8.0;
        let (titles, _) = ui.allocate_exact_size(vec2(width, title_height), Sense::hover());
        for (at, side) in shown.iter().enumerate() {
            let galley = ui.painter().layout_no_wrap(
                self.titles.get(*side).cloned().unwrap_or_default(),
                title_font.clone(),
                theme.muted(),
            );
            ui.painter().with_clip_rect(titles).galley(
                pos2(x_of(at) + 12.0, titles.center().y - galley.size().y / 2.0),
                galley,
                theme.muted(),
            );
        }
        let border = Stroke::new(1.0, theme.border());
        ui.painter()
            .hline(titles.x_range(), titles.bottom(), border);
        let font = theme.mono(tokens.font_size_sm);
        let char_width = ui.fonts_mut(|fonts| fonts.glyph_width(&font, '0'));
        let mut scroll = egui::ScrollArea::vertical()
            .id_salt(id.with("sides"))
            .max_height(240.0)
            .auto_shrink([false, true]);
        if let Some(offset) = memory.apply[0].take() {
            crate::scroll_region::land_jump(ui);
            scroll = scroll.vertical_scroll_offset(offset);
        }
        let output = scroll.show(ui, |ui| {
            ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
            let visible = ui.clip_rect();
            let top = ui.cursor().min.y;
            let mut columns = Vec::new();
            for (at, side) in shown.iter().enumerate() {
                let rect =
                    Rect::from_x_y_ranges(x_of(at)..=x_of(at) + pane_width, visible.y_range());
                let last = blocks
                    .iter()
                    .rev()
                    .find_map(|block| block.lines.get(*side)?.last())
                    .map_or(0, |line| line.number);
                // `.ui-merge-view__number { min-width: 3ch; padding: 0 8px }`, marker `0 4px`.
                let numbers = last.to_string().len().max(3) as f32 * char_width + 16.0;
                let content = rect.left() + numbers + char_width + 8.0 + 4.0;
                let pane_id = id.with(("pane", *side));
                let pane = ui.interact(rect, pane_id, Sense::FOCUSABLE);
                let title = self.titles.get(*side).cloned().unwrap_or_default();
                pane.widget_info(|| WidgetInfo::labeled(Role::Group, true, &title));
                let max = (memory.widths.get(*side).copied().unwrap_or_default() + 12.0
                    - (rect.right() - content))
                    .max(0.0);
                let offset = scroll_sideways(ui, &pane, pane_id.with("x"), max);
                if pane.has_focus() {
                    let step = ui.input_mut(|input| {
                        let mut step = 0.0;
                        if input.consume_key(egui::Modifiers::NONE, egui::Key::ArrowDown) {
                            step -= ROW * 2.0;
                        }
                        if input.consume_key(egui::Modifiers::NONE, egui::Key::ArrowUp) {
                            step += ROW * 2.0;
                        }
                        if input.consume_key(egui::Modifiers::NONE, egui::Key::PageDown) {
                            step -= visible.height();
                        }
                        if input.consume_key(egui::Modifiers::NONE, egui::Key::PageUp) {
                            step += visible.height();
                        }
                        step
                    });
                    if step != 0.0 {
                        keep_focus(ui);
                        ui.scroll_with_delta(vec2(0.0, step));
                    }
                }
                columns.push((
                    Column {
                        side: *side,
                        rect,
                        content,
                        offset,
                    },
                    pane,
                ));
            }
            memory.side_tops.clear();
            for block in blocks {
                memory.side_tops.push(ui.cursor().min.y - top);
                let height = block.rows as f32 * ROW;
                let (rect, _) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
                let current = block.conflict.is_some() && block.conflict == memory.current;
                for (column, _) in &columns {
                    let drawn = paint_chunk(ui, theme, &font, id, block, column, rect, current);
                    if let Some(width) = memory.widths.get_mut(column.side) {
                        *width = width.max(drawn);
                    }
                }
            }
            memory.side_tops.push(ui.cursor().min.y - top);
            let bottom = ui.cursor().min.y;
            for (at, (column, pane)) in columns.iter().enumerate() {
                if at > 0 {
                    ui.painter()
                        .vline(column.rect.left() - 0.5, top..=bottom, border);
                }
                if focus_visible(pane) {
                    let rect = column
                        .rect
                        .intersect(Rect::from_x_y_ranges(column.rect.x_range(), top..=bottom));
                    paint_focus_inset(ui.painter(), rect, CornerRadius::ZERO, theme);
                }
            }
        });
        memory.offsets[0] = output.state.clamped_offset().y;
        for (at, _) in shown.iter().enumerate().skip(1) {
            ui.painter().vline(x_of(at) - 0.5, titles.y_range(), border);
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
        let width = ui.available_width();
        let title_font = theme.font(tokens.font_size_sm, Weight::Strong);
        let title_height = tokens.font_size_sm * 1.5 + 8.0;
        let (titles, _) = ui.allocate_exact_size(vec2(width, title_height), Sense::hover());
        let galley = ui.painter().layout_no_wrap(
            strings::MERGE_VIEW_RESULT.to_owned(),
            title_font,
            theme.muted(),
        );
        ui.painter().galley(
            pos2(
                titles.left() + 12.0,
                titles.center().y - galley.size().y / 2.0,
            ),
            galley,
            theme.muted(),
        );
        ui.painter().hline(
            titles.x_range(),
            titles.bottom(),
            Stroke::new(1.0, theme.border()),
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
        let output = scroll.show(ui, |ui| {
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
            ui.ctx().accesskit_node_builder(ui.unique_id(), |node| {
                node.set_role(Role::Group);
                node.set_label(group_title);
            });
            ui.spacing_mut().item_spacing = vec2(8.0, 4.0);
            ui.set_width(ui.available_width());
            ui.horizontal_wrapped(|ui| {
                ui.label(
                    egui::RichText::new(&title)
                        .font(theme.font(tokens.font_size_md, Weight::Strong))
                        .color(theme.text()),
                );
                ui.label(
                    egui::RichText::new(if resolved {
                        strings::MERGE_VIEW_RESOLVED
                    } else {
                        strings::MERGE_VIEW_UNRESOLVED
                    })
                    .font(theme.font(tokens.font_size_sm, Weight::Regular))
                    .color(theme.muted()),
                );
                ui.spacing_mut().item_spacing.x = 4.0;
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
                    if button.clicked() {
                        changed = Some(take);
                    }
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
        memory.synced = memory.offsets;
        match (moved(side, side_synced), moved(result, result_synced)) {
            (true, false) => {
                let mapped = map_offset(side, &memory.side_tops, &memory.result_tops);
                memory.apply[1] = Some(mapped);
                memory.synced[1] = mapped;
            }
            (false, true) => {
                let mapped = map_offset(result, &memory.result_tops, &memory.side_tops);
                memory.apply[0] = Some(mapped);
                memory.synced[0] = mapped;
            }
            (true, true) | (false, false) => return,
        }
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

/// One side's rows of a chunk: its lines, then hatched fillers up to the chunk's rows. Answers
/// the widest line's width.
#[expect(
    clippy::too_many_arguments,
    reason = "a drawing step of one pass, split out for length: its arguments are that pass's state, not an API"
)]
fn paint_chunk(
    ui: &Ui,
    theme: &Theme,
    font: &FontId,
    id: Id,
    block: &MergeBlock,
    column: &Column,
    rect: Rect,
    current: bool,
) -> f32 {
    let tokens = theme.tokens;
    let mut widest = 0.0_f32;
    for row in rows_in_view(ui, rect.top(), block.rows) {
        let cell = Rect::from_min_size(
            pos2(column.rect.left(), rect.top() + row as f32 * ROW),
            vec2(column.rect.width(), ROW),
        );
        let Some(line) = block
            .lines
            .get(column.side)
            .and_then(|lines| lines.get(row))
        else {
            paint_filler(ui, theme, cell);
            if current {
                ui.painter()
                    .rect_filled(cell, CornerRadius::ZERO, theme.selected());
            }
            continue;
        };
        let fill = match line.change {
            LineChange::Changed => Some(theme.tint(tokens.info.color(), tokens.tint_subtle)),
            LineChange::Conflict => Some(theme.tint(tokens.warning_fill.color(), tokens.tint)),
            LineChange::Unchanged => None,
        };
        let painter = ui.painter();
        if let Some(fill) = fill {
            painter.rect_filled(cell, CornerRadius::ZERO, fill);
        }
        if current {
            painter.rect_filled(cell, CornerRadius::ZERO, theme.selected());
        }
        let top = cell.top() + (ROW - font.size * 1.25) / 2.0;
        let number = painter.layout_no_wrap(line.number.to_string(), font.clone(), theme.muted());
        let marker_left = column.content - 4.0 - (font.size * 0.6 + 8.0);
        painter.galley(
            pos2(marker_left - 8.0 - number.size().x, top),
            number,
            theme.muted(),
        );
        let marker = match line.change {
            LineChange::Changed => "\u{2022}",
            LineChange::Conflict => "!",
            LineChange::Unchanged => "",
        };
        let mark = painter.layout_no_wrap(marker.to_owned(), font.clone(), theme.muted());
        painter.galley(pos2(marker_left + 4.0, top), mark, theme.muted());
        let text = painter.layout_no_wrap(line.text.clone(), font.clone(), theme.text());
        widest = widest.max(text.size().x);
        let view = Rect::from_x_y_ranges(column.content..=column.rect.right(), cell.y_range());
        ui.painter()
            .with_clip_rect(view.intersect(ui.clip_rect()))
            .galley(
                pos2(column.content - column.offset, top),
                text,
                theme.text(),
            );
        // RC-MERGE-VIEW-4.1: a row reads its change and number, its value the line's text.
        let node = ui.interact(
            cell,
            id.with(("line", column.side, line.number)),
            Sense::hover(),
        );
        let change = match line.change {
            LineChange::Changed => "changed",
            LineChange::Conflict => "conflict",
            LineChange::Unchanged => "unchanged",
        };
        let label = strings::merge_view_line(change, line.number);
        let value = line.text.clone();
        node.widget_info(|| {
            let mut info = WidgetInfo::labeled(Role::Row, true, &label);
            info.current_text_value = Some(value.clone());
            info
        });
    }
    widest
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
    response.widget_info(|| WidgetInfo::labeled(Role::Label, true, lines.join("\n")));
}
