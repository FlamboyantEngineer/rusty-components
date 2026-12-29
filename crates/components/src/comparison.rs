//! What the comparisons share (`TextDiff`, `MergeView`, `TreeCompare`, `RedlineCompare`): the
//! header strip with its navigation between changes, and the panes of numbered lines.

use egui::{
    CornerRadius, FontId, Id, Key, Margin, Modifiers, Rangef, Rect, Response, Sense, Stroke, Ui,
    WidgetInfo, accesskit::Role, pos2, text::LayoutJob, vec2,
};
use rusty_theme::{Size, Theme};

use crate::common::access::Describe as _;
use crate::{
    Button, Glyph, Variant,
    common::{focus_visible, paint_focus_inset},
    sideways_scroll::{keep_focus, scroll_sideways},
};

/// `.ui-text-diff__line > td, .ui-merge-view__line > td { height: 20px }`.
pub(crate) const ROW: f32 = 20.0;

/// The strip above a comparison (`.ui-text-diff__header`: `padding: 2px 4px 2px 12px`, surface, a
/// rule under it), its content in a row.
pub(crate) fn header_strip(ui: &mut Ui, theme: &Theme, content: impl FnOnce(&mut Ui)) {
    let header = egui::Frame::new()
        .fill(theme.surface())
        .inner_margin(Margin {
            left: 12,
            right: 4,
            top: 2,
            bottom: 2,
        })
        .show(ui, |ui| ui.horizontal(content));
    let rect = header.response.rect;
    ui.painter().hline(
        rect.x_range(),
        rect.bottom(),
        Stroke::new(1.0, theme.border()),
    );
}

/// The type of the lines and the width of a number column.
pub(crate) struct Metrics {
    pub font: FontId,
    char_width: f32,
    number_width: f32,
}

impl Metrics {
    /// For lines numbered up to `last_number`: `.ui-text-diff__number { min-width: 3ch; padding:
    /// 0 8px }`.
    pub fn new(ui: &Ui, theme: &Theme, last_number: usize) -> Self {
        let font = theme.mono(theme.tokens.font_size_sm);
        let char_width = ui.fonts_mut(|fonts| fonts.glyph_width(&font, '0'));
        let digits = last_number.to_string().len().max(3);
        Self {
            font,
            char_width,
            number_width: digits as f32 * char_width + 16.0,
        }
    }
}

/// A pane of numbered lines, in screen points.
pub(crate) struct Pane {
    pub rect: Rect,
    /// Where the markers' column starts, after the numbers.
    marker: f32,
    /// Where the lines' text starts, and how far it is scrolled sideways.
    content: f32,
    offset: f32,
    response: Response,
}

impl Pane {
    /// The pane over `rect`, its part of the view: a focusable group named `name` that the arrow,
    /// Home and End, Page Up and Page Down keys scroll, with `columns` number columns; `drawn` is
    /// its widest line.
    pub fn show(
        ui: &Ui,
        id: Id,
        name: &str,
        rect: Rect,
        (metrics, columns): (&Metrics, usize),
        drawn: f32,
    ) -> Self {
        let marker = rect.left() + columns as f32 * metrics.number_width;
        // `.ui-text-diff__marker { padding: 0 4px }`, content `padding: 0 12px 0 4px`.
        let content = marker + metrics.char_width + 8.0 + 4.0;
        let response = ui.interact(rect, id, Sense::FOCUSABLE);
        response.describe(&|| WidgetInfo::labeled(Role::Group, true, name));
        let max_offset = (drawn + 12.0 - (rect.right() - content)).max(0.0);
        let offset = scroll_sideways(ui, &response, id.with("x"), max_offset);
        if response.has_focus() {
            let step = scroll_step(ui, rect.height());
            if step != 0.0 {
                keep_focus(ui);
                ui.scroll_with_delta(vec2(0.0, step));
            }
        }
        Self {
            rect,
            marker,
            content,
            offset,
            response,
        }
    }

    /// The focus ring, over the lines drawn between the heights `lines`.
    pub fn finish(&self, ui: &Ui, theme: &Theme, lines: Rangef) {
        if focus_visible(&self.response) {
            let rows = Rect::from_x_y_ranges(self.rect.x_range(), lines);
            paint_focus_inset(
                ui.painter(),
                self.rect.intersect(rows),
                CornerRadius::ZERO,
                theme,
            );
        }
    }
}

/// A line of a pane as it is drawn and read.
pub(crate) struct Line<'l> {
    /// Its number in each number column.
    pub numbers: &'l [Option<usize>],
    pub marker: &'l str,
    pub fill: Option<egui::Color32>,
    /// It belongs to the current change.
    pub current: bool,
    pub text: LayoutJob,
    /// What its row reads, and the text it holds.
    pub label: &'l str,
    pub value: &'l str,
    /// Its row's id, and whether it takes the focus.
    pub id: Id,
    pub sense: Sense,
}

/// Draws a line over `cell`: its fill, numbers, marker and text, cut to the pane, and its row's
/// node. Answers the text's width with the row.
pub(crate) fn code_line(
    ui: &Ui,
    theme: &Theme,
    metrics: &Metrics,
    pane: &Pane,
    cell: Rect,
    line: Line<'_>,
) -> (f32, Response) {
    let painter = ui.painter();
    if let Some(fill) = line.fill {
        painter.rect_filled(cell, CornerRadius::ZERO, fill);
    }
    if line.current {
        painter.rect_filled(cell, CornerRadius::ZERO, theme.selected());
    }
    let top = cell.top() + (ROW - metrics.font.size * 1.25) / 2.0;
    let mut right = pane.rect.left();
    for number in line.numbers {
        right += metrics.number_width;
        if let Some(number) = number {
            let galley =
                painter.layout_no_wrap(number.to_string(), metrics.font.clone(), theme.muted());
            painter.galley(
                pos2(right - 8.0 - galley.size().x, top),
                galley,
                theme.muted(),
            );
        }
    }
    let marker =
        painter.layout_no_wrap(line.marker.to_owned(), metrics.font.clone(), theme.muted());
    let marker_x = pane.marker + (metrics.char_width + 8.0 - marker.size().x) / 2.0;
    painter.galley(pos2(marker_x, top), marker, theme.muted());
    let text = ui.fonts_mut(|fonts| fonts.layout_job(line.text));
    let width = text.size().x;
    let view = Rect::from_x_y_ranges(pane.content..=pane.rect.right(), cell.y_range());
    painter
        .with_clip_rect(view.intersect(ui.clip_rect()))
        .galley(pos2(pane.content - pane.offset, top), text, theme.text());
    let row = ui.interact(cell, line.id, line.sense);
    row.describe(&|| {
        let mut info = WidgetInfo::labeled(Role::Row, true, line.label);
        info.current_text_value = Some(line.value.to_owned());
        info
    });
    (width, row)
}

/// `.ui-text-diff__filler`: a hatch of thin lines at -45 degrees, every 5 points.
pub(crate) fn paint_filler(ui: &Ui, theme: &Theme, cell: Rect) {
    let tokens = theme.tokens;
    let color = theme.tint(theme.border(), tokens.tint_border);
    // Only the lines that cross the part in view: a cell may be far taller, or endless.
    let seen = cell.intersect(ui.clip_rect());
    if !seen.is_positive() {
        return;
    }
    let painter = ui.painter().with_clip_rect(seen);
    let stroke = Stroke::new(1.0, color);
    let start = cell.left() - cell.height();
    let first = seen.left() - (cell.bottom() - seen.top());
    let mut x = start + ((first - start) / 5.0).floor().max(0.0) * 5.0;
    let end = seen.right() - (cell.bottom() - seen.bottom());
    while x < end {
        painter.line_segment(
            [pos2(x, cell.bottom()), pos2(x + cell.height(), cell.top())],
            stroke,
        );
        x += 5.0;
    }
}

/// A step between changes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Step {
    Previous,
    Next,
}

impl Step {
    /// The change this step goes to from `current` of `count`: the next is the first before any
    /// move and none past the last, the previous none before any move or at the first.
    pub(crate) fn target(self, current: Option<usize>, count: usize) -> Option<usize> {
        match self {
            Self::Next => Some(current.map_or(0, |at| at + 1)).filter(|next| *next < count),
            Self::Previous => current?.checked_sub(1),
        }
    }

    /// Whether there is a change to go to: with Previous, then with Next.
    pub(crate) fn enabled(current: Option<usize>, count: usize) -> [bool; 2] {
        [Self::Previous, Self::Next].map(|step| step.target(current, count).is_some())
    }
}

/// `n` and `p` (either case) while focus is inside `inside`, outside `excluded` and outside text
/// inputs, without Alt, Control or Command.
pub(crate) fn step_keys(ui: &Ui, inside: Option<Rect>, excluded: &[Rect]) -> Option<Step> {
    let ctx = ui.ctx();
    let focused = ctx.memory(egui::Memory::focused)?;
    let rect = ctx.read_response(focused)?.rect;
    if !crate::focus::inside(ui, inside)
        || excluded.iter().any(|widget| widget.intersects(rect))
        || ctx.text_edit_focused()
    {
        return None;
    }
    let modifiers = ui.input(|input| input.modifiers);
    if modifiers.alt || modifiers.ctrl || modifiers.command || modifiers.mac_cmd {
        return None;
    }
    let pressed = |key: Key| {
        ui.input_mut(|input| {
            input.consume_key(Modifiers::NONE, key) || input.consume_key(Modifiers::SHIFT, key)
        })
    };
    if pressed(Key::N) {
        return Some(Step::Next);
    }
    if pressed(Key::P) {
        return Some(Step::Previous);
    }
    None
}

/// The previous and next icon buttons at the end of a horizontal row
/// (`.ui-text-diff__navigation`, and the merge view's and tree comparison's), laid out left to
/// right after a space of at least `gap` so Previous comes first in focus order; `width`
/// remembers their width from the last frame. Disabled buttons stay in the tab order when
/// `focusable_when_disabled`.
pub(crate) fn change_navigation(
    ui: &mut Ui,
    labels: [&str; 2],
    enabled: [bool; 2],
    width: &mut f32,
    gap: f32,
    focusable_when_disabled: bool,
) -> Option<Step> {
    let room = ui.max_rect().right() - ui.cursor().min.x - *width;
    ui.add_space(room.max(gap));
    let start = ui.cursor().min.x;
    ui.spacing_mut().item_spacing.x = 2.0;
    let mut step = None;
    for ((glyph, label), (enabled, kind)) in [
        (Glyph::ChevronUp, labels[0]),
        (Glyph::ChevronDown, labels[1]),
    ]
    .into_iter()
    .zip(enabled.into_iter().zip([Step::Previous, Step::Next]))
    {
        let button = Button::icon(glyph, label)
            .variant(Variant::Ghost)
            .size(Size::Sm)
            .enabled(enabled)
            .focusable_when_disabled(focusable_when_disabled);
        if ui.add(button).clicked() {
            step = Some(kind);
        }
    }
    *width = ui.min_rect().right() - start;
    step
}

/// How far the arrow and page keys move a pane down its lines, `page` high.
fn scroll_step(ui: &Ui, page: f32) -> f32 {
    let keys = [
        (Key::ArrowDown, -ROW * 2.0),
        (Key::ArrowUp, ROW * 2.0),
        (Key::PageDown, -page),
        (Key::PageUp, page),
    ];
    ui.input_mut(|input| {
        keys.into_iter()
            .filter(|(key, _)| input.consume_key(Modifiers::NONE, *key))
            .map(|(_, step)| step)
            .sum()
    })
}
