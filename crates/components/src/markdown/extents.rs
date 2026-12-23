//! Long runs of blocks and list items: only the ones near the view are drawn, the others leave
//! their room (RC-MARKDOWN-2.17).

use std::sync::Arc;

use egui::{Rangef, Ui, vec2};

use super::{Context, MarkdownDocument};
use crate::common::memory::{recall, remember};

/// Up to this many blocks or items draw whole, so assistive technology reads all of them.
const DRAWN_WHOLE: usize = 100;

/// What one block or item took when it was last drawn.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Extent {
    height: f32,
    /// How many of the document's keys it used.
    keys: usize,
    /// How many focusable parts it holds.
    stops: usize,
}

/// A run's extents as last drawn, and the part that held focus.
#[derive(Clone)]
struct Extents {
    parts: Arc<Vec<Extent>>,
    focused: Option<usize>,
    /// The key holds its address.
    _document: Arc<MarkdownDocument>,
}

/// Draws `count` parts top-down with `gap` above each but the first. Of a long run it draws the
/// parts within a view's height of the view, the one that holds focus and the nearest ones with
/// links before and after, so Tab goes on from link to link; the others keep the room they took
/// when they were last drawn.
pub(super) fn draw_run<'c, 'r>(
    ui: &mut Ui,
    context: &mut Context<'c, 'r>,
    count: usize,
    gap: &dyn Fn(usize) -> f32,
    draw: &mut dyn FnMut(&mut Ui, &mut Context<'c, 'r>, usize),
) {
    if count <= DRAWN_WHOLE {
        for index in 0..count {
            if index > 0 {
                ui.add_space(gap(index));
            }
            draw(ui, context, index);
        }
        return;
    }
    let id = context.key().with("extents");
    let width = ui.available_width();
    let key = egui::util::hash((
        Arc::as_ptr(context.document).addr(),
        [width, ui.ctx().pixels_per_point()].map(f32::to_bits),
    ));
    let known: Option<Extents> =
        recall(ui.ctx(), id, key).filter(|known: &Extents| known.parts.len() == count);
    // A heading to scroll to may be in any part.
    let left_out = match &known {
        Some(known) if context.scroll_to.is_none() => left_out(ui, known, gap),
        _ => Vec::new(),
    };
    let focus = ui.memory(egui::Memory::focused);
    let holds_focus = |ui: &Ui| {
        focus.is_some_and(|id| {
            ui.ctx()
                .viewport(|view| view.this_pass.widgets.contains(id))
        })
    };
    let mut focused = None;
    let mut had_focus = holds_focus(ui);
    let mut parts = Vec::with_capacity(count);
    for index in 0..count {
        if index > 0 {
            ui.add_space(gap(index));
        }
        if left_out.get(index) == Some(&true)
            && let Some(&part) = known.as_ref().and_then(|known| known.parts.get(index))
        {
            ui.allocate_space(vec2(width, part.height));
            context.next += part.keys;
            context.stops += part.stops;
            parts.push(part);
            continue;
        }
        let (top, keys, stops) = (ui.cursor().top(), context.next, context.stops);
        draw(ui, context, index);
        parts.push(Extent {
            height: ui.cursor().top() - top,
            keys: context.next - keys,
            stops: context.stops - stops,
        });
        if !had_focus && holds_focus(ui) {
            had_focus = true;
            focused = Some(index);
        }
    }
    let same = known
        .as_ref()
        .is_some_and(|known| known.focused == focused && *known.parts == parts);
    if !same {
        let extents = Extents {
            parts: Arc::new(parts),
            focused,
            _document: Arc::clone(context.document),
        };
        remember(ui.ctx(), id, key, extents);
    }
}

/// Which parts of the run stay out of this frame.
fn left_out(ui: &Ui, known: &Extents, gap: &dyn Fn(usize) -> f32) -> Vec<bool> {
    let clip = ui.clip_rect();
    // Links just past the view are there for Tab to reach.
    let view = clip.y_range().expand(clip.height());
    let mut out = Vec::with_capacity(known.parts.len());
    let mut y = ui.cursor().top();
    // The parts above the view, and those up to its end.
    let (mut start, mut end) = (0, 0);
    for (index, part) in known.parts.iter().enumerate() {
        if index > 0 {
            y += gap(index);
        }
        let seen = Rangef::new(y, y + part.height).intersects(view);
        y += part.height;
        if seen {
            end = index + 1;
        } else if y <= view.min {
            (start, end) = (index + 1, index + 1);
        }
        out.push(!seen);
    }
    // The nearest links around the view and around the focused part.
    let stop = |index: &usize| known.parts.get(*index).is_some_and(|part| part.stops > 0);
    let count = known.parts.len();
    let mut around = vec![(start, end)];
    around.extend(known.focused.map(|index| (index, index + 1)));
    for (start, end) in around {
        for index in [(0..start).rev().find(stop), (end..count).find(stop)]
            .into_iter()
            .chain([known.focused])
            .flatten()
        {
            if let Some(shown) = out.get_mut(index) {
                *shown = false;
            }
        }
    }
    out
}
