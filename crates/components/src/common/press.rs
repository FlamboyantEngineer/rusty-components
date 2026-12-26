//! One press for one key, where a press landed, and what a press on a link opens.

use egui::{
    Context, Event, Id, InputState, Key, LayerId, Modifiers, OpenUrl, Pos2, Rect, Response, Sense,
    Ui, accesskit::Action, response::Flags,
};

use super::layer::in_layer;
use crate::safe_url::runs_script;

/// `response` without the clicks of a held key: egui turns every Enter and Space event of the
/// focused widget into a click, the repeats of a held key included. A control is pressed once for
/// each time the key goes down (RC-FOCUS-1.4); a pointer's click and one asked by assistive
/// technology stay. Wrap the `interact` of a control in this before anything reads `clicked`.
///
/// Windows offers no click on a control that says whether it is open, only Expand or Collapse,
/// whichever would change it: here either is a click (RC-FOCUS-2.4).
pub(crate) fn once(mut response: Response) -> Response {
    if response.enabled()
        && response.sense.senses_click()
        && response.ctx.input(|input| {
            input.has_accesskit_action_request(response.id, Action::Expand)
                || input.has_accesskit_action_request(response.id, Action::Collapse)
        })
    {
        response.flags.insert(Flags::FAKE_PRIMARY_CLICKED);
        return response;
    }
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

/// Whether `key` went down this pass, for a control that reads its keys itself: unlike egui's
/// `key_pressed`, a held key's repeats do not count (RC-FOCUS-1.4).
pub(crate) fn down(input: &InputState, key: Key) -> bool {
    input.events.iter().any(|event| {
        matches!(event, Event::Key { key: pressed, pressed: true, repeat: false, .. } if *pressed == key)
    })
}

/// Takes `key` with `modifiers` from the input as egui's `consume_key` does, its repeats too, and
/// gives whether it went down this pass: a held key's repeats do not count (RC-FOCUS-1.4).
pub(crate) fn take(input: &mut InputState, modifiers: Modifiers, key: Key) -> bool {
    let mut down = false;
    input.events.retain(|event| {
        let Event::Key {
            key: pressed,
            pressed: true,
            repeat,
            modifiers: held,
            ..
        } = event
        else {
            return true;
        };
        if *pressed != key || !held.matches_logically(modifiers) {
            return true;
        }
        down |= !*repeat;
        false
    });
    down
}

/// The response of a button drawn by hand at `rect`: a click, and one press for each time a key
/// goes down ([`once`]).
pub(crate) fn button(ui: &Ui, rect: Rect, id: Id) -> Response {
    once(ui.interact(rect, id, Sense::click()))
}

/// Where the pointer went down in this pass, on the screen.
pub(crate) fn pressed_at(ctx: &Context) -> Option<Pos2> {
    ctx.input(|input| {
        let pressed = input.pointer.any_pressed();
        input.pointer.interact_pos().filter(|_| pressed)
    })
}

/// Whether the press of this pass landed on one of the `parts` of a control on `layer`; `None`
/// without a press.
pub(crate) fn pressed_on(ctx: &Context, layer: LayerId, parts: &[Rect]) -> Option<bool> {
    let at = in_layer(ctx, layer, pressed_at(ctx)?);
    Some(parts.iter().any(|part| part.contains(at)))
}

/// Whether the press of this pass landed in the popup at `rect`, which stands on the screen.
pub(crate) fn pressed_within(ctx: &Context, rect: Rect) -> bool {
    pressed_at(ctx).is_some_and(|pos| rect.contains(pos))
}

/// Opens the `url` of a pressed link as a browser does: in the same tab, or in a new one while
/// Ctrl (Cmd on a Mac) is held (RC-LIST-ROW-2.1).
pub(crate) fn follow(ui: &Ui, url: &str) {
    let new_tab = ui.input(|input| input.modifiers.command);
    open_link(ui.ctx(), url, new_tab);
}

/// Opens the `url` a host gave a link, whatever its scheme, but nothing for an address that would
/// run as script (RC-LINK-1.3), nor one the host follows itself (RC-LINK-2.1).
pub(crate) fn open_link(ctx: &Context, url: &str, new_tab: bool) {
    if !crate::host_links::take(ctx, url) && !runs_script(url) {
        ctx.open_url(OpenUrl {
            url: url.to_owned(),
            new_tab,
        });
    }
}
