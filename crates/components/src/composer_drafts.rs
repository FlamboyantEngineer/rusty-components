//! The drafts the two composers keep: in egui's memory, or in its saved memory, where the drafts
//! of one kind of message are one value, so egui never picks some of them to drop
//! (RC-MESSAGE-COMPOSER-3.6, RC-COMMENT-COMPOSER-1.5).

use egui::{Context, Id};

use crate::common::memory::Kept;

/// How many drafts of one kind are saved: past them the one changed longest ago goes.
#[cfg(feature = "persistence")]
const SAVED: usize = 200;

/// The saved drafts by their composer's id, the one changed last at the end.
#[cfg(feature = "persistence")]
#[derive(Clone, serde::Serialize, serde::Deserialize)]
struct Saved<T> {
    drafts: Vec<(u64, T)>,
}

#[cfg(feature = "persistence")]
impl<T> Default for Saved<T> {
    fn default() -> Self {
        Self { drafts: Vec::new() }
    }
}

#[cfg(feature = "persistence")]
impl<T: Kept> Saved<T> {
    fn with<R>(ctx: &Context, change: impl FnOnce(&mut Self) -> R) -> R {
        let id = Id::unique("rusty-components composer drafts");
        ctx.data_mut(|data| change(data.get_persisted_mut_or_default::<Self>(id)))
    }

    fn put(&mut self, id: u64, draft: Option<T>) {
        self.drafts.retain(|(of, _)| *of != id);
        self.drafts.extend(draft.map(|draft| (id, draft)));
        let past = self.drafts.len().saturating_sub(SAVED);
        self.drafts.drain(..past);
    }
}

/// The draft under `id`, from the saved ones when it is one the application saves.
pub(crate) fn load_draft<T: Kept>(ctx: &Context, id: Id, saved: bool) -> Option<T> {
    #[cfg(feature = "persistence")]
    if saved {
        // Earlier versions saved each draft as a value of its own.
        if let Some(draft) = ctx.data_mut(|data| data.get_persisted::<T>(id)) {
            store_draft(ctx, id, true, Some(draft));
        }
        return Saved::with(ctx, |saved: &mut Saved<T>| {
            let mut drafts = saved.drafts.iter();
            drafts
                .find(|(of, _)| *of == id.value())
                .map(|(_, draft)| draft.clone())
        });
    }
    let _ = saved;
    ctx.data(|data| data.get_temp(id))
}

/// Stores the draft under `id`, among the saved ones when it is one the application saves;
/// `None` removes it.
pub(crate) fn store_draft<T: Kept>(ctx: &Context, id: Id, saved: bool, draft: Option<T>) {
    #[cfg(feature = "persistence")]
    if saved {
        ctx.data_mut(|data| data.remove::<T>(id));
        Saved::with(ctx, |saved| saved.put(id.value(), draft));
        return;
    }
    let _ = saved;
    ctx.data_mut(|data| match draft {
        Some(draft) => {
            data.insert_temp(id, draft);
        }
        None => data.remove::<T>(id),
    });
}

#[cfg(all(test, feature = "persistence"))]
mod tests {
    use super::*;

    /// The application closed and started again: what egui saved, read back.
    fn restarted(ctx: &Context) -> Context {
        let file = ctx.data(serde_json::to_string).unwrap_or_default();
        let next = Context::default();
        next.data_mut(|data| *data = serde_json::from_str(&file).unwrap_or_default());
        next
    }

    fn draft(ctx: &Context, id: &str) -> Option<String> {
        load_draft(ctx, Id::unique(id), true)
    }

    // RC-MESSAGE-COMPOSER-3.6, RC-COMMENT-COMPOSER-1.5: a long draft of one conversation leaves
    // the drafts of the others saved, however many runs ago they were opened.
    #[test]
    fn a_long_draft_keeps_the_others() {
        let mut ctx = Context::default();
        store_draft(
            &ctx,
            Id::unique("first"),
            true,
            Some("a careful answer".to_owned()),
        );
        ctx = restarted(&restarted(&ctx));
        store_draft(&ctx, Id::unique("second"), true, Some("x".repeat(300_000)));
        ctx = restarted(&restarted(&ctx));
        assert_eq!(draft(&ctx, "first").as_deref(), Some("a careful answer"));
        assert_eq!(draft(&ctx, "second").map(|text| text.len()), Some(300_000));
    }

    // RC-MESSAGE-COMPOSER-3.6: a draft an earlier version saved as its own value is found once
    // and moves among the others.
    #[test]
    fn drafts_of_earlier_versions_are_found() {
        let id = Id::unique("first");
        let mut ctx = Context::default();
        ctx.data_mut(|data| data.insert_persisted(id, "from before".to_owned()));
        ctx = restarted(&ctx);
        assert_eq!(draft(&ctx, "first").as_deref(), Some("from before"));
        store_draft::<String>(&ctx, id, true, None);
        ctx = restarted(&ctx);
        assert_eq!(draft(&ctx, "first"), None);
    }

    // RC-MESSAGE-COMPOSER-3.6: past two hundred drafts the one changed longest ago goes.
    #[test]
    fn the_oldest_draft_goes_past_the_bound() {
        let ctx = Context::default();
        for index in 0..=SAVED {
            store_draft(&ctx, Id::unique(index), true, Some(index.to_string()));
            // The first is still being written.
            store_draft(&ctx, Id::unique(0_usize), true, Some("kept".to_owned()));
        }
        let kept = |index: usize| load_draft::<String>(&ctx, Id::unique(index), true);
        assert_eq!(kept(0).as_deref(), Some("kept"));
        assert_eq!(kept(1), None);
        assert_eq!(kept(2).as_deref(), Some("2"));
        assert_eq!(kept(SAVED), Some(SAVED.to_string()));
    }
}
