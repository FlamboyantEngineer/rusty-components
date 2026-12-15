//! Announcements of activity at most once every two seconds (`activity-announcer.tsx`).

use egui::{Id, Ui};

/// How long announcements of one part stand apart, in seconds.
const INTERVAL: f64 = 2.0;

/// Announces what `next` returns, in the polite region of `announcer`, at most once every two
/// seconds: `next` receives what was last announced (`None` the first time) and returns the text
/// to announce now, or `None`. While the interval runs, nothing is asked and a frame is asked for
/// when it ends, so changes that arrive sooner are announced together, as they stand then.
pub(crate) fn throttled_announce<S: Clone + Send + Sync + 'static>(
    ui: &Ui,
    id: Id,
    current: S,
    next: impl FnOnce(Option<&S>, &S) -> Option<String>,
) {
    let now = ui.input(|input| input.time);
    let (last_at, announced): (Option<f64>, Option<S>) =
        ui.data(|data| data.get_temp(id)).unwrap_or((None, None));
    if let Some(at) = last_at {
        let wait = at + INTERVAL - now;
        if wait > 0.0 {
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_secs_f64(wait));
            return;
        }
    }
    match next(announced.as_ref(), &current) {
        Some(text) => {
            crate::Announcer::new(id).announce(ui.ctx(), text, crate::Politeness::Polite);
            ui.data_mut(|data| data.insert_temp(id, (Some(now), Some(current))));
        }
        None if announced.is_none() => {
            ui.data_mut(|data| data.insert_temp(id, (last_at, Some(current))));
        }
        None => {}
    }
}

/// Keeps the announcements of `id` in the accessibility tree.
pub(crate) fn show_announcements(ui: &mut Ui, id: Id) {
    crate::Announcer::new(id).show(ui);
}
