//! One press for one key, and what a press on a link opens.

use egui::{Context, Event, Key, OpenUrl, Response, Ui, accesskit::Action, response::Flags};

use crate::safe_url::runs_script;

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

/// Opens the `url` of a pressed link as a browser does: in the same tab, or in a new one while
/// Ctrl (Cmd on a Mac) is held (RC-LIST-ROW-2.1).
pub(crate) fn follow(ui: &Ui, url: &str) {
    let new_tab = ui.input(|input| input.modifiers.command);
    open_link(ui.ctx(), url, new_tab);
}

/// Opens the `url` a host gave a link, whatever its scheme, but nothing for an address that would
/// run as script (RC-LINK-1.3).
pub(crate) fn open_link(ctx: &Context, url: &str, new_tab: bool) {
    if !runs_script(url) {
        ctx.open_url(OpenUrl {
            url: url.to_owned(),
            new_tab,
        });
    }
}
