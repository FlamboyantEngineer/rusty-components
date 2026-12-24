//! Places annotation cards in a margin beside their anchors without overlap
//! (`stack-cards.ts`, RC-ANNOTATION-LAYER-2.2 and 2.8).

use crate::common::sort::OrderOnce as _;

/// What the cards before the current one do where they do not fit between the margin's top and
/// the current card's anchor (`CardCrowding`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum CardCrowding {
    /// Start at the top and push the current card down.
    #[default]
    Push,
    /// Start above the margin's top, so the current card stays level with its anchor.
    Overflow,
    /// Spread evenly between the top and the current card, each later one drawn over the one
    /// before it but its first lines.
    Overlap,
}

/// A card to place: the top of its anchor in the margin (`None` when the anchor is gone) and its
/// height.
#[derive(Clone, Debug, PartialEq)]
pub struct CardInput {
    /// The annotation's id.
    pub id: String,
    /// The top of its anchor, in pixels from the margin's top.
    pub anchor_top: Option<f32>,
    /// The card's height.
    pub height: f32,
}

/// Where a card goes, in pixels from the top of the margin.
#[derive(Clone, Debug, PartialEq)]
pub struct CardPlacement {
    /// The annotation's id.
    pub id: String,
    /// The card's top.
    pub top: f32,
    /// The annotation has no anchor.
    pub orphaned: bool,
}

/// Stacks cards in the order of their anchors, each as close to its anchor as the cards before it
/// allow (`stackAnnotationCards`). The current card stays level with its anchor where the cards
/// before it fit above it: they move up from it, and the cards after it move down; where they do
/// not fit, `crowding` says what they do. Cards whose anchor is gone follow the others in their
/// given order.
pub fn stack_annotation_cards(
    cards: &[CardInput],
    current: Option<&str>,
    gap: f32,
    crowding: CardCrowding,
) -> Vec<CardPlacement> {
    let mut anchored: Vec<(&CardInput, f32)> = cards
        .iter()
        .filter_map(|card| card.anchor_top.map(|top| (card, top)))
        .collect();
    // A stable sort keeps the given order of anchors at the same top.
    anchored.order_by(|a, b| a.1.total_cmp(&b.1));
    let mut tops: Vec<f32> = anchored.iter().map(|(_, top)| *top).collect();
    let current_index = anchored
        .iter()
        .position(|(card, _)| Some(card.id.as_str()) == current)
        .unwrap_or(0);
    let mut next = tops.get(current_index).copied();
    for ((card, _), top) in anchored
        .iter()
        .zip(tops.iter_mut())
        .take(current_index)
        .rev()
    {
        if let Some(next) = next {
            *top = top.min(next - gap - card.height);
        }
        next = Some(*top);
    }
    let overlaps = crowding == CardCrowding::Overlap && tops.first().is_some_and(|top| *top < 0.0);
    if overlaps {
        // Spread the cards before the current one between the top and the current card.
        let current_top = tops.get(current_index).copied().unwrap_or_default();
        let step = (current_top - gap).max(0.0) / current_index as f32;
        for (index, (top, (_, anchor))) in tops
            .iter_mut()
            .zip(&anchored)
            .enumerate()
            .take(current_index)
        {
            *top = anchor.min(index as f32 * step);
        }
    } else if crowding == CardCrowding::Push
        && let Some(first) = tops.first_mut()
    {
        // Downwards from the margin's top: cards that did not fit push the current one down.
        *first = first.max(0.0);
    }
    let from = if overlaps { current_index + 1 } else { 1 };
    let mut above = None;
    for (index, ((card, _), top)) in anchored.iter().zip(tops.iter_mut()).enumerate() {
        if index >= from
            && let Some(above) = above
        {
            *top = top.max(above);
        }
        above = Some(*top + card.height + gap);
    }
    let mut placements: Vec<CardPlacement> = anchored
        .iter()
        .zip(&tops)
        .map(|((card, _), top)| CardPlacement {
            id: card.id.clone(),
            top: *top,
            orphaned: false,
        })
        .collect();
    let mut bottom = anchored
        .iter()
        .zip(&tops)
        .fold(0.0_f32, |end, ((card, _), top)| {
            end.max(top + card.height + gap)
        });
    for card in cards.iter().filter(|card| card.anchor_top.is_none()) {
        placements.push(CardPlacement {
            id: card.id.clone(),
            top: bottom,
            orphaned: true,
        });
        bottom += card.height + gap;
    }
    placements
}
