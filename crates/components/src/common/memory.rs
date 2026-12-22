//! Typed access to egui's temporary memory, written once so each stored type compiles one copy of
//! egui's generic `Context::read` and `Context::write` instead of one per call site, and a keyed
//! memo whose results are freed once no widget asks for them.
//!
//! Which to use:
//! - [`load`] and [`store`] for small `Copy` or cheap state;
//! - [`store_if_changed`] for state that is the same on most frames (no write, no lock, at rest);
//! - [`take_state`] and [`put_state`] for a widget's whole memory struct with maps or strings in
//!   it: moved out and back into the same slot, never cloned (put it back on every path);
//! - [`with_memory`] for state that callers and closures both reach: kept behind a shared cell, so
//!   a read clones a pointer, not the maps;
//! - [`load_kept`] and [`store_kept`] for state that the `persistence` feature saves;
//! - [`memo`] for a result derived from inputs (a parsed document, a diff), not for what the user
//!   did.

use std::{
    any::Any,
    collections::HashMap,
    hash::Hash,
    sync::{Arc, Mutex},
};

use egui::{Context, Id, util::id_type_map::RawKey};

/// What egui's temporary memory can hold.
pub(crate) trait Temp: 'static + Any + Clone + Send + Sync {}

impl<T: 'static + Any + Clone + Send + Sync> Temp for T {}

/// The value stored under `id`, cloned out.
pub(crate) fn load<T: Temp>(ctx: &Context, id: Id) -> Option<T> {
    ctx.data(|data| data.get_temp(id))
}

/// The value stored under `id`, or the type's default.
#[allow(dead_code, reason = "shared helper the size review's area fixes adopt")]
pub(crate) fn load_or_default<T: Temp + Default>(ctx: &Context, id: Id) -> T {
    load(ctx, id).unwrap_or_default()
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

/// Removes the value stored under `id` and returns it.
#[allow(dead_code, reason = "shared helper the size review's area fixes adopt")]
pub(crate) fn remove<T: Temp + Default>(ctx: &Context, id: Id) -> Option<T> {
    ctx.data_mut(|data| data.remove_temp(id))
}

/// Moves the state under `id` out, leaving the default in its slot: no clone of its maps or
/// strings. Give it back with [`put_state`] on every path, early returns included.
pub(crate) fn take_state<T: Temp + Default>(ctx: &Context, id: Id) -> T {
    ctx.data_mut(|data| std::mem::take(data.get_temp_mut_or_default::<T>(id)))
}

/// Puts state taken with [`take_state`] back into its slot (no new allocation for the slot).
pub(crate) fn put_state<T: Temp + Default>(ctx: &Context, id: Id, state: T) {
    ctx.data_mut(|data| *data.get_temp_mut_or_default::<T>(id) = state);
}

/// Runs `change` on the state under `id`, kept behind a shared cell: a read clones the cell's
/// pointer, not the state. The context is not locked while `change` runs, so it may use the
/// context; it must not call `with_memory` for the same `id` again. The cell is its own type:
/// [`load`] of `T` under the same `id` does not find it.
#[allow(dead_code, reason = "shared helper the size review's area fixes adopt")]
pub(crate) fn with_memory<T, R>(ctx: &Context, id: Id, change: impl FnOnce(&mut T) -> R) -> R
where
    T: 'static + Default + Send,
{
    let cell: Arc<Mutex<T>> =
        ctx.data_mut(|data| data.get_temp_mut_or_default::<Shared<T>>(id).0.clone());
    // A poisoned cell only means a widget panicked mid-change; the state is still the widget's.
    let mut state = cell
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    change(&mut state)
}

/// The shared cell [`with_memory`] stores.
#[allow(dead_code, reason = "shared helper the size review's area fixes adopt")]
struct Shared<T>(Arc<Mutex<T>>);

impl<T> Clone for Shared<T> {
    fn clone(&self) -> Self {
        Self(Arc::clone(&self.0))
    }
}

impl<T: Default> Default for Shared<T> {
    fn default() -> Self {
        Self(Arc::new(Mutex::new(T::default())))
    }
}

/// State the `persistence` feature keeps in egui's persisted memory, which eframe saves; without
/// the feature, temporary state.
#[cfg(feature = "persistence")]
#[allow(dead_code, reason = "shared helper the size review's area fixes adopt")]
pub(crate) trait Kept: egui::util::id_type_map::SerializableAny {}

#[cfg(feature = "persistence")]
impl<T: egui::util::id_type_map::SerializableAny> Kept for T {}

/// State the `persistence` feature keeps in egui's persisted memory, which eframe saves; without
/// the feature, temporary state.
#[cfg(not(feature = "persistence"))]
#[allow(dead_code, reason = "shared helper the size review's area fixes adopt")]
pub(crate) trait Kept: Temp {}

#[cfg(not(feature = "persistence"))]
impl<T: Temp> Kept for T {}

/// The state under `id`: the saved one when the `persistence` feature is on, else (or when
/// nothing was saved) the temporary one.
#[allow(dead_code, reason = "shared helper the size review's area fixes adopt")]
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
#[allow(dead_code, reason = "shared helper the size review's area fixes adopt")]
pub(crate) fn store_kept<T: Kept>(ctx: &Context, id: Id, state: T, persist: bool) {
    #[cfg(feature = "persistence")]
    if persist {
        ctx.data_mut(|data| data.insert_persisted(id, state));
        return;
    }
    let _ = persist;
    store(ctx, id, state);
}

/// The memo's entries of one value type: by widget id, the hash of the inputs it was computed
/// from, the pass it was last asked for in, and the result.
struct Memos<V> {
    pass: u32,
    entries: HashMap<Id, (u64, u32, V)>,
}

impl<V> Default for Memos<V> {
    fn default() -> Self {
        Self {
            pass: 0,
            entries: HashMap::new(),
        }
    }
}

impl<V: 'static + Send + Sync> egui::cache::CacheTrait for Memos<V> {
    /// At the end of each pass, frees the results no widget asked for during it.
    fn update(&mut self) {
        let pass = self.pass;
        self.entries.retain(|_, (_, used, _)| *used == pass);
        self.pass = self.pass.wrapping_add(1);
    }

    fn len(&self) -> usize {
        self.entries.len()
    }
}

/// The result `compute` derives from `inputs` for the widget `id`: computed again only when the
/// inputs' hash changes, and freed after a pass in which the widget did not ask for it (it is
/// computed again when the widget returns). One result is kept per widget. `compute` runs with the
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

/// The [`memo`] result under `id` when it was computed from inputs hashing to `key`, kept for
/// another pass. With [`remember`], for a widget that keeps only some of its results.
pub(crate) fn recall<V>(ctx: &Context, id: Id, key: u64) -> Option<V>
where
    V: 'static + Clone + Send + Sync,
{
    ctx.memory_mut(|memory| {
        let memos = memory.caches.cache::<Memos<V>>();
        let pass = memos.pass;
        memos
            .entries
            .get_mut(&id)
            .filter(|(hash, _, _)| *hash == key)
            .map(|(_, used, value)| {
                *used = pass;
                value.clone()
            })
    })
}

/// Keeps `value` as the [`memo`] result under `id`, computed from inputs hashing to `key`.
pub(crate) fn remember<V>(ctx: &Context, id: Id, key: u64, value: V)
where
    V: 'static + Clone + Send + Sync,
{
    ctx.memory_mut(|memory| {
        let memos = memory.caches.cache::<Memos<V>>();
        let pass = memos.pass;
        memos.entries.insert(id, (key, pass, value));
    });
}

/// How many [`memo`] results of type `V` are kept.
#[cfg(test)]
pub(crate) fn held<V: 'static + Send + Sync>(ctx: &Context) -> usize {
    ctx.memory_mut(|memory| egui::cache::CacheTrait::len(memory.caches.cache::<Memos<V>>()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pass(ctx: &Context, run: impl FnMut(&Context)) {
        let mut run = run;
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| run(ui.ctx()));
        output.textures_delta.clear();
    }

    #[test]
    fn stores_loads_and_removes() {
        let ctx = Context::default();
        let id = Id::unique("state");
        assert_eq!(load::<u32>(&ctx, id), None);
        assert_eq!(load_or_default::<u32>(&ctx, id), 0);
        store(&ctx, id, 7_u32);
        assert_eq!(load::<u32>(&ctx, id), Some(7));
        assert_eq!(remove::<u32>(&ctx, id), Some(7));
        assert_eq!(load::<u32>(&ctx, id), None);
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
    fn shares_state_through_a_cell() {
        let ctx = Context::default();
        let id = Id::unique("shared");
        with_memory(&ctx, id, |count: &mut u32| *count += 1);
        let seen = with_memory(&ctx, id, |count: &mut u32| {
            *count += 1;
            *count
        });
        assert_eq!(seen, 2);
        // The cell is not the plain type.
        assert_eq!(load::<u32>(&ctx, id), None);
    }

    #[test]
    fn keeps_state_temporarily_without_persistence_asked() {
        let ctx = Context::default();
        let id = Id::unique("kept");
        store_kept(&ctx, id, 3_u8, false);
        assert_eq!(load_kept::<u8>(&ctx, id), Some(3));
    }

    // The memo computes once per inputs, again when they change, and frees a result after a pass
    // that did not ask for it.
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
        pass(&ctx, |_| {});
        assert_eq!(
            held::<Arc<usize>>(&ctx),
            0,
            "a pass without the widget frees its result"
        );
        pass(&ctx, |ctx| assert_eq!(*ask(ctx, "abcd"), 4));
        assert_eq!(computed.get(), 3, "a returning widget computes again");
    }
}
