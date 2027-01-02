//! Long runs of blocks and list items: only the ones near the view are drawn, the others leave
//! their room (RC-MARKDOWN-2.17).

use std::sync::Arc;

use egui::{Rangef, Ui, vec2};

use super::{Context, MarkdownDocument};
use crate::{
    TokenKind,
    common::memory::{recall, remember},
    message_reference::MessageReferencePresentation,
};

/// Up to this many blocks or items draw whole, so assistive technology reads all of them.
const DRAWN_WHOLE: usize = 100;

/// Up to this many parts past the view are measured in one pass: the rest of a longer run stands as
/// high as the measured ones on average and is measured in the passes after, so a book opens at
/// once.
const MEASURED_AT_ONCE: usize = 1000;

/// What one block or item took when it was last drawn.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Extent {
    height: f32,
    /// How wide the run was once it was drawn, so a bubble keeps the width of its text.
    width: f32,
    /// How many of the document's keys it used.
    keys: usize,
    /// How many focusable parts it holds.
    stops: usize,
    /// Whether it was drawn at all; its height is a guess until then.
    measured: bool,
}

/// A run's extents as last drawn, and the part that held focus.
#[derive(Clone)]
struct Extents {
    parts: Arc<Vec<Extent>>,
    focused: Option<usize>,
    /// The document they were drawn from.
    document: Arc<MarkdownDocument>,
    /// The pills and chips its blocks name by number, for the document's own run.
    tokens: Arc<Tokens>,
}

type Tokens = (
    Vec<(String, TokenKind)>,
    Vec<Option<(String, MessageReferencePresentation)>>,
);

impl Extents {
    /// How many of the first parts are still what the run draws: all of the same document, and
    /// the equal leading blocks of one whose text changed, such as an answer that grows.
    fn kept(&self, context: &Context<'_, '_>, count: usize) -> usize {
        if Arc::ptr_eq(&self.document, context.document) {
            return if self.parts.len() == count { count } else { 0 };
        }
        let (pills, chips) = &*self.tokens;
        if !starts_alike(pills, &context.pills) || !starts_alike(chips, &context.chips) {
            return 0;
        }
        let (old, new) = (&self.document.children, &context.document.children);
        old.iter().zip(new).take_while(|(a, b)| a == b).count()
    }
}

/// Whether the shorter of two lists starts the other.
fn starts_alike<T: PartialEq>(a: &[T], b: &[T]) -> bool {
    a.iter().zip(b).all(|(a, b)| a == b)
}

/// Draws `count` parts top-down with `gap` above each but the first. Of a long run it draws the
/// parts within a view's height of the view, the one that holds focus and the nearest ones with
/// links before and after, so Tab goes on from link to link; the others keep the room they took
/// when they were last drawn, or a guess of it in the first passes of a very long run. `own` is the run of the document's own blocks, which keep their
/// room while the text after them changes.
pub(super) fn draw_run<'c, 'r>(
    ui: &mut Ui,
    context: &mut Context<'c, 'r>,
    (count, own): (usize, bool),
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
        (!own).then(|| Arc::as_ptr(context.document).addr()),
        [width, ui.ctx().pixels_per_point()].map(f32::to_bits),
    ));
    let known: Option<Extents> = recall(ui.ctx(), id, key);
    let kept = known.as_ref().map_or(0, |known| known.kept(context, count));
    let known_parts = known
        .as_ref()
        .and_then(|known| known.parts.get(..kept))
        .unwrap_or_default();
    // A heading to scroll to may be in any part.
    let left_out = match &known {
        Some(known) if context.scroll_to.is_none() => left_out(ui, known_parts, known.focused, gap),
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
    let far = ui.clip_rect().bottom() + ui.clip_rect().height();
    // What may still be measured in this pass, and the parts measured so far with their height.
    let mut left = MEASURED_AT_ONCE;
    let (mut measured, mut total) = (0_usize, 0.0_f32);
    for index in 0..count {
        if index > 0 {
            ui.add_space(gap(index));
        }
        let past = match (known_parts.get(index), left_out.get(index)) {
            (Some(&part), Some(true)) => Some(part),
            (None, _) if context.scroll_to.is_none() && ui.cursor().top() > far => Some(Extent {
                height: total / measured.max(1) as f32,
                width: 0.0,
                keys: 0,
                stops: 0,
                measured: false,
            }),
            _ => None,
        };
        let to_measure = past.is_some_and(|part| !part.measured) && left > 0;
        if let Some(part) = past.filter(|_| !to_measure) {
            if part.measured {
                measured += 1;
                total += part.height;
            }
            ui.allocate_space(vec2(part.width, part.height));
            context.next += part.keys;
            context.stops += part.stops;
            parts.push(part);
            continue;
        }
        left = left.saturating_sub(usize::from(to_measure));
        let (top, keys, stops) = (ui.cursor().top(), context.next, context.stops);
        draw(ui, context, index);
        measured += 1;
        total += ui.cursor().top() - top;
        parts.push(Extent {
            height: ui.cursor().top() - top,
            width: ui.min_rect().right() - ui.max_rect().left(),
            keys: context.next - keys,
            stops: context.stops - stops,
            measured: true,
        });
        if !had_focus && holds_focus(ui) {
            had_focus = true;
            focused = Some(index);
        }
    }
    if parts.iter().any(|part| !part.measured) {
        ui.ctx().request_repaint();
    }
    let same = known.as_ref().is_some_and(|known| {
        Arc::ptr_eq(&known.document, context.document)
            && known.focused == focused
            && *known.parts == parts
    });
    if !same {
        let tokens = if own {
            Arc::new((context.pills.clone(), context.chips.clone()))
        } else {
            Arc::default()
        };
        let extents = Extents {
            parts: Arc::new(parts),
            focused,
            document: Arc::clone(context.document),
            tokens,
        };
        remember(ui.ctx(), id, key, extents);
    }
}

/// Which parts of the run stay out of this frame.
fn left_out(
    ui: &Ui,
    parts: &[Extent],
    focused: Option<usize>,
    gap: &dyn Fn(usize) -> f32,
) -> Vec<bool> {
    let clip = ui.clip_rect();
    // Links just past the view are there for Tab to reach.
    let view = clip.y_range().expand(clip.height());
    let mut out = Vec::with_capacity(parts.len());
    let mut y = ui.cursor().top();
    // The parts above the view, and those up to its end.
    let (mut start, mut end) = (0, 0);
    for (index, part) in parts.iter().enumerate() {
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
    let stop = |index: &usize| parts.get(*index).is_some_and(|part| part.stops > 0);
    let count = parts.len();
    let mut around = vec![(start, end)];
    around.extend(focused.map(|index| (index, index + 1)));
    for (start, end) in around {
        for index in [(0..start).rev().find(stop), (end..count).find(stop)]
            .into_iter()
            .chain([focused])
            .flatten()
        {
            if let Some(shown) = out.get_mut(index) {
                *shown = false;
            }
        }
    }
    out
}
