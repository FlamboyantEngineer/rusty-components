//! One press for one key, and what a press on a link opens.

use egui::{
    Event, Id, Key, OpenUrl, Rect, Response, Sense, Ui, accesskit::Action, response::Flags,
};

/// `response` without the clicks of a held key: egui turns every Enter and Space event of the
/// focused widget into a click, the repeats of a held key included. A control is pressed once for
/// each time the key goes down (RC-FOCUS-1.4); a pointer's click and one asked by assistive
/// technology stay. Wrap the `interact` of a control in this before anything reads `clicked`.
pub(crate) fn once(mut response: Response) -> Response {
    if response.flags.contains(Flags::FAKE_PRIMARY_CLICKED) {
        let pressed = response.ctx.input(|input| {
            input.has_accesskit_action_request(response.id, Action::Click)
                || input.events.iter().any(|event| {
                    matches!(
                        event,
                        Event::Key {
                            key: Key::Enter | Key::Space,
                            pressed: true,
                            repeat: false,
                            ..
                        }
                    )
                })
        });
        response.flags.set(Flags::FAKE_PRIMARY_CLICKED, pressed);
    }
    response
}

/// The response of a button drawn by hand at `rect`: a click, and one press for each time a key
/// goes down ([`once`]).
pub(crate) fn button(ui: &Ui, rect: Rect, id: Id) -> Response {
    once(ui.interact(rect, id, Sense::click()))
}

/// Opens the `url` of a pressed link as a browser does: in the same tab, or in a new one while
/// Ctrl (Cmd on a Mac) is held (RC-LIST-ROW-2.1).
pub(crate) fn follow(ui: &Ui, url: &str) {
    let new_tab = ui.input(|input| input.modifiers.command);
    ui.ctx().open_url(if new_tab {
        OpenUrl::new_tab(url)
    } else {
        OpenUrl::same_tab(url)
    });
}
