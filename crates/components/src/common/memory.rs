//! Typed access to egui's temporary memory, written once so each stored type compiles one copy of
//! egui's generic `Context::read` and `Context::write` instead of one per call site, and a keyed
//! memo whose results are freed once no widget asks for them.
//!
//! Which to use:
//! - [`load`] and [`store`] for small `Copy` or cheap state;
//! - [`store_if_changed`] for state that is the same on most frames (no write, no lock, at rest);
//! - [`take_state`] and [`put_state`] for a widget's whole memory struct with maps or strings in
//!   it: moved out and back into the same slot, never cloned (put it back on every path);
//! - [`load_kept`] and [`store_kept`] for state that the `persistence` feature saves;
//! - [`recall_drawn`] and [`keep_drawn`] for state that matters only while its part is drawn;
//! - [`recall_settled`] and [`keep_settled`] for a field's draft, which stays only while it differs
//!   from what the field would start with;
//! - [`memo`] for a result derived from inputs (a parsed document, a diff), not for what the user
//!   did.

use std::{any::Any, collections::HashMap, hash::Hash};

use egui::{Context, Id, util::id_type_map::RawKey};

/// What egui's temporary memory can hold.
pub(crate) trait Temp: 'static + Any + Clone + Send + Sync {}

impl<T: 'static + Any + Clone + Send + Sync> Temp for T {}

/// The value stored under `id`, cloned out.
pub(crate) fn load<T: Temp>(ctx: &Context, id: Id) -> Option<T> {
    ctx.data(|data| data.get_temp(id))
}

/// Stores `value` under `id`.
pub(crate) fn store<T: Temp>(ctx: &Context, id: Id, value: T) {
    ctx.data_mut(|data| data.insert_temp(id, value));
}

/// Stores `value` under `id` unless the same value is there already; says whether it wrote. At
/// rest this takes only the shared read lock.
pub(crate) fn store_if_changed<T: Temp + PartialEq>(ctx: &Context, id: Id, value: T) -> bool {
    let same = ctx.data(|data| {
        data.get_temp_raw(RawKey::new::<T>(id))
            .and_then(|stored| stored.downcast_ref::<T>())
            .is_some_and(|stored| *stored == value)
    });
    if !same {
        store(ctx, id, value);
    }
    !same
}

/// Moves the state under `id` out, leaving the default in its slot: no clone of its maps or
/// strings. Give it back with [`put_state`] on every path, early returns included.
#[cfg(feature = "data-views")]
pub(crate) fn take_state<T: Temp + Default>(ctx: &Context, id: Id) -> T {
    ctx.data_mut(|data| std::mem::take(data.get_temp_mut_or_default::<T>(id)))
}

/// Puts state taken with [`take_state`] back into its slot (no new allocation for the slot).
#[cfg(feature = "data-views")]
pub(crate) fn put_state<T: Temp + Default>(ctx: &Context, id: Id, state: T) {
    ctx.data_mut(|data| *data.get_temp_mut_or_default::<T>(id) = state);
}

/// State the `persistence` feature keeps in egui's persisted memory, which eframe saves; without
/// the feature, temporary state.
#[cfg(feature = "persistence")]
pub(crate) trait Kept: egui::util::id_type_map::SerializableAny {}

#[cfg(feature = "persistence")]
impl<T: egui::util::id_type_map::SerializableAny> Kept for T {}

/// State the `persistence` feature keeps in egui's persisted memory, which eframe saves; without
/// the feature, temporary state.
#[cfg(not(feature = "persistence"))]
pub(crate) trait Kept: Temp {}

#[cfg(not(feature = "persistence"))]
impl<T: Temp> Kept for T {}

/// The state under `id`: the saved one when the `persistence` feature is on, else (or when
/// nothing was saved) the temporary one.
pub(crate) fn load_kept<T: Kept>(ctx: &Context, id: Id) -> Option<T> {
    #[cfg(feature = "persistence")]
    {
        ctx.data_mut(|data| data.get_persisted(id).or_else(|| data.get_temp(id)))
    }
    #[cfg(not(feature = "persistence"))]
    {
        load(ctx, id)
    }
}

/// Stores `state` under `id`: saved when `persist` is asked and the `persistence` feature is on,
/// else temporary.
pub(crate) fn store_kept<T: Kept>(ctx: &Context, id: Id, state: T, persist: bool) {
    #[cfg(feature = "persistence")]
    if persist {
        ctx.data_mut(|data| data.insert_persisted(id, state));
        return;
    }
    let _ = persist;
    store(ctx, id, state);
}

/// How many passes a [`memo`] result or [`recall_drawn`] state outlives the last pass that asked for
/// it, at least: enough for the passes other windows of the application run in between.
const LINGER: u32 = 64;

/// State of parts that are drawn now, by id: the pass it was last asked for in, and the state.
struct Drawn<V> {
    pass: u32,
    entries: HashMap<Id, (u32, V)>,
}

impl<V> Drawn<V> {
    /// The state under `id`, asked for in this pass.
    fn recall(&mut self, id: Id) -> Option<&V> {
        let pass = self.pass;
        self.entries.get_mut(&id).map(|(used, value)| {
            *used = pass;
            &*value
        })
    }
}

impl<V> Default for Drawn<V> {
    fn default() -> Self {
        Self {
            pass: 0,
            entries: HashMap::new(),
        }
    }
}

impl<V: 'static + Send + Sync> egui::cache::CacheTrait for Drawn<V> {
    /// At the end of a pass, now and then: frees what nothing asked for lately.
    fn update(&mut self) {
        self.pass = self.pass.wrapping_add(1);
        let pass = self.pass;
        if pass.is_multiple_of(LINGER) {
            self.entries
                .retain(|_, (used, _)| pass.wrapping_sub(*used) <= LINGER);
        }
    }

    fn len(&self) -> usize {
        self.entries.len()
    }
}

/// The result `compute` derives from `inputs` for the widget `id`: computed again only when the
/// inputs' hash changes, and freed some passes after the last one that asked for it, as
/// [`keep_drawn`] state (a widget that returns later computes it again). One result is kept per widget. `compute` runs with the
/// context unlocked, so it may lay out text. Keep `V` cheap to clone, an `Arc` for anything large.
pub(crate) fn memo<K, V>(ctx: &Context, id: Id, inputs: &K, compute: impl FnOnce() -> V) -> V
where
    K: Hash + ?Sized,
    V: 'static + Clone + Send + Sync,
{
    let key = egui::util::hash(inputs);
    if let Some(value) = recall(ctx, id, key) {
        return value;
    }
    let value = compute();
    remember(ctx, id, key, value.clone());
    value
}

/// The [`memo`] result under `id` when it was computed from inputs hashing to `key`, kept as long
/// as it is asked for. With [`remember`], for a widget that keeps only some of its results.
pub(crate) fn recall<V>(ctx: &Context, id: Id, key: u64) -> Option<V>
where
    V: 'static + Clone + Send + Sync,
{
    ctx.memory_mut(|memory| {
        memory
            .caches
            .cache::<Drawn<(u64, V)>>()
            .recall(id)
            .filter(|(hash, _)| *hash == key)
            .map(|(_, value)| value.clone())
    })
}

/// Keeps `value` as the [`memo`] result under `id`, computed from inputs hashing to `key`.
pub(crate) fn remember<V>(ctx: &Context, id: Id, key: u64, value: V)
where
    V: 'static + Clone + Send + Sync,
{
    keep_drawn(ctx, id, (key, value));
}

/// The state [`keep_drawn`] keeps under `id` while the part it belongs to is drawn: freed some
/// passes after the last one that asked for it, where [`store`]d state would stay for good (egui
/// frees none). For what a part that comes back may start afresh, such as a transition.
pub(crate) fn recall_drawn<V>(ctx: &Context, id: Id) -> Option<V>
where
    V: 'static + Clone + Send + Sync,
{
    ctx.memory_mut(|memory| memory.caches.cache::<Drawn<V>>().recall(id).cloned())
}

/// Keeps `value` under `id` for [`recall_drawn`].
pub(crate) fn keep_drawn<V>(ctx: &Context, id: Id, value: V)
where
    V: 'static + Clone + Send + Sync,
{
    ctx.memory_mut(|memory| {
        let drawn = memory.caches.cache::<Drawn<V>>();
        let pass = drawn.pass;
        drawn.entries.insert(id, (pass, value));
    });
}

/// The state [`keep_settled`] keeps under `id`.
pub(crate) fn recall_settled<V: Temp>(ctx: &Context, id: Id) -> Option<V> {
    load(ctx, id).or_else(|| recall_drawn(ctx, id))
}

/// Keeps a widget's state under `id` for [`recall_settled`]: for good while it holds something the
/// user did, else (`settled`: the widget would start with the same state) only while the widget is
/// drawn, as [`keep_drawn`]. Fields under ever new ids then leave nothing behind, and an unread
/// draft waits for its field to come back.
pub(crate) fn keep_settled<V: Temp>(ctx: &Context, id: Id, value: V, settled: bool) {
    if settled {
        ctx.data_mut(|data| data.remove::<V>(id));
        keep_drawn(ctx, id, value);
    } else {
        store(ctx, id, value);
    }
}

/// Forgets the state [`keep_settled`] keeps under `id`.
pub(crate) fn forget_settled<V: Temp>(ctx: &Context, id: Id) {
    ctx.data_mut(|data| data.remove::<V>(id));
    ctx.memory_mut(|memory| {
        let drawn = memory.caches.cache::<Drawn<V>>();
        drawn.entries.remove(&id);
    });
}

/// How many [`memo`] results of type `V` are kept.
#[cfg(test)]
pub(crate) fn held<V: 'static + Send + Sync>(ctx: &Context) -> usize {
    ctx.memory_mut(|memory| egui::cache::CacheTrait::len(memory.caches.cache::<Drawn<(u64, V)>>()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    fn pass(ctx: &Context, run: impl FnMut(&Context)) {
        let mut run = run;
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| run(ui.ctx()));
        output.textures_delta.clear();
    }

    #[test]
    fn stores_and_loads() {
        let ctx = Context::default();
        let id = Id::unique("state");
        assert_eq!(load::<u32>(&ctx, id), None);
        store(&ctx, id, 7_u32);
        assert_eq!(load::<u32>(&ctx, id), Some(7));
    }

    #[test]
    fn writes_only_a_changed_value() {
        let ctx = Context::default();
        let id = Id::unique("state");
        assert!(store_if_changed(&ctx, id, 1.5_f32));
        assert!(!store_if_changed(&ctx, id, 1.5_f32));
        assert!(store_if_changed(&ctx, id, 2.0_f32));
        assert_eq!(load::<f32>(&ctx, id), Some(2.0));
    }

    #[cfg(feature = "data-views")]
    #[test]
    fn takes_and_puts_back_without_cloning() {
        let ctx = Context::default();
        let id = Id::unique("memory");
        let mut state: Vec<String> = take_state(&ctx, id);
        assert_eq!(state, Vec::<String>::new());
        state.push("kept".to_owned());
        put_state(&ctx, id, state);
        assert_eq!(load::<Vec<String>>(&ctx, id), Some(vec!["kept".to_owned()]));
        let taken: Vec<String> = take_state(&ctx, id);
        assert_eq!(taken, vec!["kept".to_owned()]);
        // While out, the slot holds the default.
        assert_eq!(load::<Vec<String>>(&ctx, id), Some(Vec::new()));
    }

    #[test]
    fn keeps_state_temporarily_without_persistence_asked() {
        let ctx = Context::default();
        let id = Id::unique("kept");
        store_kept(&ctx, id, 3_u8, false);
        assert_eq!(load_kept::<u8>(&ctx, id), Some(3));
    }

    // The memo computes once per inputs, again when they change, and frees a result some passes
    // after the last one that asked for it.
    #[test]
    fn memo_reuses_recomputes_and_frees() {
        let ctx = Context::default();
        let id = Id::unique("memo");
        let computed = std::cell::Cell::new(0);
        let ask = |ctx: &Context, input: &str| {
            memo(ctx, id, input, || {
                computed.set(computed.get() + 1);
                Arc::new(input.len())
            })
        };
        pass(&ctx, |ctx| assert_eq!(*ask(ctx, "abc"), 3));
        pass(&ctx, |ctx| assert_eq!(*ask(ctx, "abc"), 3));
        assert_eq!(computed.get(), 1, "the same inputs reuse the result");
        pass(&ctx, |ctx| assert_eq!(*ask(ctx, "abcd"), 4));
        assert_eq!(computed.get(), 2, "new inputs compute again");
        assert_eq!(held::<Arc<usize>>(&ctx), 1);
        for _ in 0..2 * LINGER {
            pass(&ctx, |_| {});
        }
        assert_eq!(
            held::<Arc<usize>>(&ctx),
            0,
            "the passes without the widget free its result"
        );
        pass(&ctx, |ctx| assert_eq!(*ask(ctx, "abcd"), 4));
        assert_eq!(computed.get(), 3, "a returning widget computes again");
    }

    // A second window's passes ask for nothing of the first; its results stay all the same.
    #[test]
    fn memo_outlives_the_passes_of_another_window() {
        let ctx = Context::default();
        let id = Id::unique("memo");
        let mut computed = 0;
        let other = egui::ViewportId::from_hash_of("other");
        for _ in 0..3 {
            pass(&ctx, |ctx| {
                memo(ctx, id, "abc", || computed += 1);
            });
            let mut input = egui::RawInput {
                viewport_id: other,
                ..Default::default()
            };
            input.viewports.insert(other, egui::ViewportInfo::default());
            let mut output = ctx.run_ui(input, |_| {});
            output.textures_delta.clear();
        }
        assert_eq!(computed, 1);
    }
}
