//! Items of a scrolling collection that drag: by mouse from anywhere on them, by finger after a
//! long press, so a swipe scrolls (RC-DRAG-HANDLE-1.4).

use egui::{Event, Id, Response, Sense, Ui};

/// Whether the reader last pointed with a finger, as opposed to a mouse. egui gives a press to
/// the widgets of the pass before it, so an item has to know before the finger comes down.
fn by_finger(ui: &Ui) -> bool {
    let key = Id::unique("rusty-by-finger");
    let now = ui.input(|input| {
        let touched = |event: &Event| matches!(event, Event::Touch { .. });
        let moused = |event: &Event| {
            matches!(
                event,
                Event::PointerMoved(_) | Event::PointerButton { pressed: true, .. }
            )
        };
        if input.any_touches() || input.events.iter().any(touched) {
            Some(true)
        } else {
            input.events.iter().any(moused).then_some(false)
        }
    });
    ui.data_mut(|data| {
        if let Some(finger) = now {
            data.insert_temp(key, finger);
        }
        data.get_temp(key).unwrap_or(false)
    })
}

/// What an item adds to its sense to drag: nothing by finger, so the scroll area behind it takes
/// a swipe.
pub(crate) fn drag_sense(ui: &Ui) -> Sense {
    if by_finger(ui) {
        Sense::empty()
    } else {
        Sense::DRAG
    }
}

/// Whether the item's drag starts this pass: the mouse drags it, or a finger held it for a long
/// press. egui then holds the drag for the item until the finger lifts.
pub(crate) fn drag_started(ui: &Ui, response: &Response) -> bool {
    if response.long_touched() {
        ui.ctx().set_dragged_id(response.id);
        super::drag::begin(response);
        return true;
    }
    response.drag_started() && !by_finger(ui)
}
