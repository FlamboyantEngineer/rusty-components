//! One press for one key.

use egui::{Event, Key, Response, accesskit::Action, response::Flags};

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
