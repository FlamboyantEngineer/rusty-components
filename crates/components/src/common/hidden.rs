//! Giving back what a widget keeps for its reader once the widget is no longer shown: a host that
//! keys an editor by record leaves one behind for every record it opened.

use std::collections::HashMap;

use egui::{Context, Id, Ui, ViewportId};

/// The passes of its window a widget may miss before it is released: about a second of drawing,
/// so a quick look at another tab forgets nothing.
pub(crate) const HIDDEN_PASSES: u64 = 60;

/// Gives back what is kept under an id; `false` asks again after the next pass.
type Release = fn(&Context, Id) -> bool;

/// The widgets shown lately and what releases each.
#[derive(Default)]
struct Shown(HashMap<Id, Mark>);

struct Mark {
    viewport: ViewportId,
    /// The window's own pass count: a window at rest draws no pass, and what it shows stays.
    pass: u64,
    release: Release,
}

/// Notes that the widget `id` is shown in this pass: `release` runs once its window drew
/// [`HIDDEN_PASSES`] without it, or closed. Call it every pass.
pub(crate) fn release_when_hidden(ctx: &Context, id: Id, release: Release) {
    let mark = Mark {
        viewport: ctx.viewport_id(),
        pass: ctx.cumulative_pass_nr(),
        release,
    };
    ctx.plugin_or_default::<Shown>().lock().0.insert(id, mark);
}

impl egui::Plugin for Shown {
    fn debug_name(&self) -> &'static str {
        "rusty-components/hidden"
    }

    fn on_end_pass(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx();
        let (viewport, pass) = (ctx.viewport_id(), ctx.cumulative_pass_nr());
        self.0.retain(|id, mark| {
            let hidden = if mark.viewport == viewport {
                pass.saturating_sub(mark.pass) > HIDDEN_PASSES
            } else {
                ctx.input(|input| !input.raw.viewports.contains_key(&mark.viewport))
            };
            !(hidden && (mark.release)(ctx, *id))
        });
    }
}
