//! The editor's problem navigation, hover tip, diagnostics list and find row (RC-CODE-EDITOR-3,
//! RC-CODE-EDITOR-7).

use std::ops::Range;

use egui::{
    Align, Area, Color32, Event, Galley, Id, Key, Layout, Modifiers, Order, Pos2, Rect, Ui,
    accesskit, pos2, text::CCursor, vec2,
};
use rusty_theme::Theme;

use super::{
    CodeEditor, Memory, Tip, apply_edit,
    diagnostics::{self, Mark},
    edit::{edit, selection},
    search, severity_color,
};
use crate::FindBar;
use crate::common::access::accesskit_node;
use crate::common::keys::take_exact;
use crate::common::part::str_part;
use crate::common::text_edit::{byte_to_char, char_to_byte};
use crate::find_bar::FindFocus;

/// How long the hover tip stays after the pointer leaves the range and the tip, in seconds.
const TIP_LINGER: f64 = 0.3;

/// Selects `range` (bytes of `text`) in the text area `text_id`.
pub(crate) fn select(ui: &Ui, text_id: Id, text: &str, range: &Range<usize>) {
    let chars = byte_to_char(text, range.start)..byte_to_char(text, range.end);
    crate::common::text_edit::select_chars(ui, text_id, chars);
}

/// Whether Ctrl+H, Ctrl+K and Ctrl+U are shortcuts of an editor or its host, as on Windows and
/// Linux, where egui's text area would delete text: on a Mac Control with them does just that.
fn has_control_shortcuts(ui: &Ui) -> bool {
    !ui.ctx().os().is_mac()
}

/// Keeps Ctrl+H, Ctrl+K and Ctrl+U from the text area `draw` shows, whose text they would delete,
/// and leaves them to the host after it (RC-CODE-EDITOR-7.5).
pub(super) fn without_deletions<R>(ui: &mut Ui, draw: impl FnOnce(&mut Ui) -> R) -> R {
    if !has_control_shortcuts(ui) {
        return draw(ui);
    }
    let held: Vec<Event> = ui.input_mut(|input| {
        let deletes = |event: &mut Event| {
            matches!(event, Event::Key { key: Key::H | Key::K | Key::U, modifiers, .. }
                if modifiers.ctrl)
        };
        input.events.extract_if(.., deletes).collect()
    });
    let drawn = draw(ui);
    ui.input_mut(|input| input.events.extend(held));
    drawn
}

impl CodeEditor<'_> {
    /// The keys the focused editor takes before its text area: Escape over an open tip, F8 and
    /// Shift+F8, Ctrl+F and Ctrl+H. Answers a range to scroll into view.
    pub(super) fn editor_keys(
        &self,
        ui: &Ui,
        text_id: Id,
        marks: &[Mark],
        editable: bool,
        memory: &mut Memory,
    ) -> Option<Range<usize>> {
        // RC-CODE-EDITOR-3.6: the Escape that closes a tip goes no further.
        if memory.tip.is_some()
            && ui.input_mut(|input| input.consume_key(Modifiers::NONE, Key::Escape))
        {
            memory.tip = None;
        }
        // RC-CODE-EDITOR-3.5: F8 and Shift+F8 select the next and previous marked range.
        let forward = ui.input_mut(|input| {
            if take_exact(input, Modifiers::NONE, Key::F8) {
                Some(true)
            } else if take_exact(input, Modifiers::SHIFT, Key::F8) {
                Some(false)
            } else {
                None
            }
        });
        let mut reveal = None;
        if let Some(forward) = forward {
            let current = selection(ui, text_id, self.value).unwrap_or_default();
            if let Some(mark) =
                diagnostics::step(marks, &current, forward).and_then(|index| marks.get(index))
            {
                select(ui, text_id, self.value, &mark.range);
                memory.tip = Some(Tip {
                    offset: mark.range.start,
                    pinned: true,
                    hide_at: None,
                });
                if let Some(diagnostic) = self.diagnostics.get(mark.index) {
                    memory.announcement.clone_from(&diagnostic.message);
                }
                reveal = Some(mark.range.clone());
            }
        }
        // RC-CODE-EDITOR-7.1, 7.5: Ctrl+F and Ctrl+H open the find row, seeded with a one-line
        // selection.
        let pressed = |key| {
            self.allows_search && ui.input_mut(|input| input.consume_key(Modifiers::COMMAND, key))
        };
        let replaces = has_control_shortcuts(ui) && pressed(Key::H);
        if replaces || pressed(Key::F) {
            let current = selection(ui, text_id, self.value).unwrap_or_default();
            let selected = str_part(self.value, current);
            if !selected.is_empty() && !selected.contains('\n') {
                selected.clone_into(&mut memory.search.query);
            }
            memory.search.open = true;
            memory.search.focus = Some(if replaces && editable {
                FindFocus::Replacement
            } else {
                FindFocus::Query
            });
            memory.search.current = None;
        }
        reveal
    }

    /// The find row (RC-CODE-EDITOR-7). Answers a range to scroll into view, and whether it
    /// replaced text.
    pub(super) fn search_bar(
        &mut self,
        ui: &mut Ui,
        text_id: Id,
        editable: bool,
        memory: &mut Memory,
    ) -> (Option<Range<usize>>, bool) {
        let search = &mut memory.search;
        let mut matches = search.matches(self.value);
        if search
            .current
            .is_none_or(|current| current >= matches.len())
        {
            let caret = selection(ui, text_id, self.value).map_or(0, |range| range.start);
            search.current = search::first_from(&matches, caret);
        }
        let mut focus = search.focus.take();
        let in_bar = ui
            .memory(egui::Memory::focused)
            .is_some_and(|id| search.boxes.contains(&id));
        if in_bar
            && editable
            && has_control_shortcuts(ui)
            && ui.input_mut(|input| input.consume_key(Modifiers::COMMAND, Key::H))
        {
            focus = Some(FindFocus::Replacement);
        }
        let none = matches.is_empty();
        let mut bar = FindBar::new(&mut search.query)
            .id_salt(text_id.with("find"))
            .matches(Some(matches.len()), search.current)
            .closable(true)
            .focus_query(focus == Some(FindFocus::Query))
            .focus_replacement(focus == Some(FindFocus::Replacement));
        if editable {
            bar = bar
                .replacement(&mut search.replacement)
                .replace_disabled(none)
                .replace_all_disabled(none);
        }
        let response = bar.show(ui);
        search.boxes = [response.query_id]
            .into_iter()
            .chain(response.replacement_id)
            .collect();
        let mut reveal = None;
        let mut replaced = false;
        if response.query_changed {
            matches = search.matches(self.value);
            let caret = selection(ui, text_id, self.value).map_or(0, |range| range.start);
            search.current = search::first_from(&matches, caret);
            reveal = search.current.and_then(|index| matches.get(index).cloned());
        }
        if response.next || response.previous {
            reveal = search.step(response.next, &matches).or(reveal);
        }
        if editable
            && let Some(with) = response.replace
            && let Some(range) = search.current.and_then(|index| matches.get(index).cloned())
        {
            // RC-CODE-EDITOR-7.3: Replace takes the current match and moves to the next one.
            let after = range.start + with.len();
            apply_edit(ui, text_id, self.value, &edit(range, with, after..after));
            replaced = true;
            matches = search.matches(self.value);
            search.current = search::first_from(&matches, after);
            reveal = search.current.and_then(|index| matches.get(index).cloned());
        }
        if editable
            && let Some(with) = response.replace_all
            && let Some(all) = search::replace_all(self.value, &matches, &with)
        {
            apply_edit(ui, text_id, self.value, &all);
            replaced = true;
            matches = search.matches(self.value);
            search.current = search::first_from(&matches, 0);
        }
        if replaced && matches.is_empty() {
            // No match left: the disabled Replace buttons give focus to the find box.
            ui.memory_mut(|m| m.request_focus(response.query_id));
        }
        if response.close {
            // RC-CODE-EDITOR-7.4: focus returns to the text area with the current match selected.
            search.open = false;
            search.found = None;
            if let Some(range) = search.current.and_then(|index| matches.get(index)) {
                select(ui, text_id, self.value, range);
            }
            ui.memory_mut(|m| m.request_focus(text_id));
        }
        (reveal, replaced)
    }

    /// The hover tip (RC-CODE-EDITOR-3.6): the problems marked under the pointer, or at the range
    /// F8 selected, then the caller's content.
    pub(super) fn hover_tip(
        &self,
        ui: &Ui,
        id: Id,
        theme: &Theme,
        (response, galley, galley_pos): (&egui::Response, &Galley, Pos2),
        marks: &[Mark],
        memory: &mut Memory,
    ) {
        let now = ui.input(|input| input.time);
        if response.changed() || (response.lost_focus() && memory.tip.is_some_and(|t| t.pinned)) {
            memory.tip = None;
        }
        if response.changed() {
            memory.said.clear();
        }
        let pointer = ui.input(|input| input.pointer.hover_pos());
        let under = pointer
            .filter(|_| response.hovered())
            .map(|pos| crate::common::layer::in_layer(ui.ctx(), response.layer_id, pos))
            .and_then(|pos| self.offset_under(galley, galley_pos, pos));
        let over_tip = pointer.is_some_and(|pos| memory.tip_rect.is_some_and(|r| r.contains(pos)));
        // The caller is asked once for each character the pointer reaches (RC-CODE-EDITOR-3.6).
        let said = &mut memory.said;
        said.retain(|(at, _)| {
            Some(*at) == under || memory.tip.is_some_and(|tip| tip.offset == *at)
        });
        match under.filter(|&offset| !self.tip_content(theme, marks, offset, said).is_empty()) {
            Some(offset) => {
                memory.tip = Some(Tip {
                    offset,
                    pinned: false,
                    hide_at: None,
                });
            }
            None => {
                if let Some(tip) = &mut memory.tip
                    && !tip.pinned
                {
                    if over_tip {
                        tip.hide_at = None;
                    } else {
                        let hide_at = *tip.hide_at.get_or_insert(now + TIP_LINGER);
                        if now >= hide_at {
                            memory.tip = None;
                        } else {
                            ui.ctx().request_repaint();
                        }
                    }
                }
            }
        }
        let Some(tip) = memory.tip else {
            memory.tip_rect = None;
            return;
        };
        let content = self.tip_content(theme, marks, tip.offset, &mut memory.said);
        if content.is_empty() {
            memory.tip = None;
            memory.tip_rect = None;
            return;
        }
        let at = byte_to_char(self.value, tip.offset);
        let anchor = galley
            .pos_from_cursor(CCursor::new(at))
            .translate(galley_pos.to_vec2());
        let anchor = crate::common::layer::on_screen(ui.ctx(), ui.layer_id(), anchor);
        let tokens = theme.tokens;
        // `.ui-code-editor__tooltip`: `max-width: 360px; padding: 6px 8px`, raised, bordered,
        // shadowed, small type.
        let shown = Area::new(id.with("tip"))
            .order(Order::Tooltip)
            .fixed_pos(pos2(anchor.left(), anchor.bottom() + 4.0))
            .show(ui.ctx(), |ui| {
                crate::picker::popup_frame(theme)
                    .inner_margin(egui::Margin::symmetric(8, 6))
                    .show(ui, |ui| {
                        ui.set_max_width(360.0);
                        accesskit_node(ui.ctx(), ui.unique_id(), &mut |node| {
                            node.set_role(accesskit::Role::Tooltip);
                        });
                        ui.with_layout(Layout::top_down(Align::Min), |ui| {
                            ui.spacing_mut().item_spacing.y = 4.0;
                            for (text, color) in content {
                                ui.label(
                                    crate::common::rich(
                                        theme,
                                        text,
                                        theme.font(
                                            tokens.font_size_sm,
                                            rusty_theme::Weight::Regular,
                                        ),
                                    )
                                    .color(color),
                                );
                            }
                        });
                    });
            });
        memory.tip_rect = Some(shown.response.rect);
    }

    /// The tip's lines at byte `offset`: each problem marked there in its severity's tone, then
    /// the caller's content in the text tone, asked for unless `said` holds it.
    fn tip_content(
        &self,
        theme: &Theme,
        marks: &[Mark],
        offset: usize,
        said: &mut Vec<(usize, Option<String>)>,
    ) -> Vec<(String, Color32)> {
        let mut lines: Vec<(String, Color32)> = marks
            .iter()
            .filter(|mark| {
                mark.range.start <= offset
                    && (offset < mark.range.end
                        || (mark.range.is_empty() && offset == mark.range.start))
            })
            .filter_map(|mark| {
                Some((
                    self.diagnostics.get(mark.index)?.message.clone(),
                    severity_color(theme, mark.severity),
                ))
            })
            .collect();
        if let Some(hover) = self.hover {
            let known = said.iter().find(|(at, _)| *at == offset);
            let text = if let Some((_, text)) = known {
                text.clone()
            } else {
                let text = hover(self.value, offset);
                said.push((offset, text.clone()));
                text
            };
            lines.extend(text.map(|text| (text, theme.text())));
        }
        lines
    }

    /// The byte offset of the character under `pos`, if the pointer is on one.
    fn offset_under(&self, galley: &Galley, galley_pos: Pos2, pos: Pos2) -> Option<usize> {
        let local = pos - galley_pos;
        let cursor = galley.cursor_from_pos(local);
        let caret = galley.pos_from_cursor(cursor);
        // The character after the nearest boundary, or the one before it.
        let index = if local.x >= caret.left() {
            cursor.index.0
        } else {
            cursor.index.0.checked_sub(1)?
        };
        let rect = galley
            .pos_from_cursor(CCursor::new(index))
            .union(galley.pos_from_cursor(CCursor::new(index + 1)));
        if !rect
            .expand2(vec2(0.0, 0.5))
            .contains(pos2(local.x, local.y))
        {
            return None;
        }
        let offset = char_to_byte(self.value, index);
        (offset < self.value.len() && !str_part(self.value, offset..).starts_with('\n'))
            .then_some(offset)
    }

    /// The diagnostics listed below the source (RC-CODE-EDITOR-3.1): `padding: 4px 8px`, small
    /// type, each in its severity's tone. Answers the list's bottom.
    pub(super) fn diagnostic_list(
        &self,
        ui: &mut Ui,
        theme: &Theme,
        top_left: Pos2,
        width: f32,
    ) -> f32 {
        let rect = Rect::from_min_size(top_left, vec2(width, f32::INFINITY));
        let mut list = ui.new_child(crate::common::column_in(rect.shrink2(vec2(8.0, 4.0))));
        list.spacing_mut().item_spacing.y = 2.0;
        accesskit_node(list.ctx(), list.unique_id(), &mut |node| {
            node.set_role(accesskit::Role::List);
            node.set_live(accesskit::Live::Polite);
        });
        for diagnostic in self.diagnostics {
            list.label(
                crate::common::rich(
                    theme,
                    diagnostic.text(),
                    theme.font(theme.tokens.font_size_sm, rusty_theme::Weight::Regular),
                )
                .color(severity_color(theme, diagnostic.severity)),
            );
        }
        list.min_rect().bottom() + 4.0
    }
}
