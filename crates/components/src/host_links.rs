//! One policy for the links every widget opens (`specs/TEXT.md`, RC-LINK-2): the host names the
//! links it follows itself, such as places inside its own page, and the widgets report those
//! instead of opening them. ui-components routes such links through its provider's `navigate`
//! (UIC-PROVIDER-5.2); egui has no page origin to tell them by, so the host's predicate does.

use std::sync::Arc;

use egui::{Context, Id};

/// Which links the host follows itself.
type Accepts = Arc<dyn Fn(&str) -> bool + Send + Sync>;

#[derive(Clone)]
struct Policy(Accepts);

/// The host link followed last, and the pass that followed it.
#[derive(Clone, Debug)]
struct Followed {
    url: String,
    pass: u64,
}

fn policy_id() -> Id {
    Id::unique("rusty-components/host-links")
}

fn followed_id() -> Id {
    policy_id().with("followed")
}

/// Makes every widget that opens links report a link `accepts` answers `true` for instead of
/// opening it, on the desktop and in a web page alike (RC-LINK-2.1): [`crate::Markdown`],
/// [`crate::CommentText`], [`crate::CommentThread`], [`crate::MessageReference`],
/// [`crate::Chat`] and its parts, [`crate::Link`] and the others. Each reports it as it reports a
/// clicked link (`clicked_link`, `opened`), and [`host_link_followed`] reports it for the whole
/// pass. Other links open as before. Set it once; a later call replaces it.
pub fn set_host_links(ctx: &Context, accepts: impl Fn(&str) -> bool + Send + Sync + 'static) {
    let policy = Policy(Arc::new(accepts));
    ctx.data_mut(|data| data.insert_temp(policy_id(), policy));
}

/// Removes the policy of [`set_host_links`]: every link opens again.
pub fn clear_host_links(ctx: &Context) {
    ctx.data_mut(|data| data.remove::<Policy>(policy_id()));
}

/// The link the host's policy accepted in this pass, from whichever widget the reader followed
/// it in (RC-LINK-2.2).
pub fn host_link_followed(ctx: &Context) -> Option<String> {
    let followed: Option<Followed> = ctx.data(|data| data.get_temp(followed_id()));
    followed
        .filter(|followed| followed.pass == ctx.cumulative_pass_nr())
        .map(|followed| followed.url)
}

/// Whether the host follows `url` itself; if so, records it as followed in this pass. A widget
/// that would open `url` asks this first and opens nothing when it answers `true`.
pub(crate) fn take(ctx: &Context, url: &str) -> bool {
    let policy: Option<Policy> = ctx.data(|data| data.get_temp(policy_id()));
    let accepted = policy.is_some_and(|Policy(accepts)| accepts(url));
    if accepted {
        let followed = Followed {
            url: url.to_owned(),
            pass: ctx.cumulative_pass_nr(),
        };
        ctx.data_mut(|data| data.insert_temp(followed_id(), followed));
    }
    accepted
}
