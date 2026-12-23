//! One press for one key, where a press landed, and what a press on a link opens.

use egui::{
    Context, Event, Key, LayerId, OpenUrl, Pos2, Rect, Response, Ui, accesskit::Action,
    response::Flags,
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

/// Where the pointer went down in this pass, on the screen.
pub(crate) fn pressed_at(ctx: &Context) -> Option<Pos2> {
    ctx.input(|input| {
        let pressed = input.pointer.any_pressed();
        input.pointer.interact_pos().filter(|_| pressed)
    })
}

/// The place `pos` of the screen has in `layer`, whose content a zoomed scene scales.
pub(crate) fn in_layer(ctx: &Context, layer: LayerId, pos: Pos2) -> Pos2 {
    ctx.layer_transform_from_global(layer)
        .map_or(pos, |transform| transform * pos)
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
    ui.ctx().open_url(if new_tab {
        OpenUrl::new_tab(url)
    } else {
        OpenUrl::same_tab(url)
    });
}
