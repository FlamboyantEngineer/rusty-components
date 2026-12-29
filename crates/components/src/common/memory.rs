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
//! - [`own_id`] and [`own_salt`] for the id of a widget that its label names;
//! - [`memo`] for a result derived from inputs (a parsed document, a diff), not for what the user
//!   did.

use std::{
    any::{Any, TypeId},
    collections::HashMap,
    hash::Hash,
};

use egui::{Context, Id, IdSalt, Ui, ViewportId, util::id_type_map::RawKey};

/// What egui's temporary memory can hold.
pub(crate) trait Temp: 'static + Any + Clone + Send + Sync {}

impl<T: 'static + Any + Clone + Send + Sync> Temp for T {}

/// The id of a widget named by `salt`, its label: the same as `ui.make_persistent_id(salt)` for the
/// first of that name under one parent in a pass, while each repeat takes its number into its id,
/// so two of one label keep their own state (RC-FIELD-6.8). Ask once per widget and pass; a salt
/// the host gave is used as it is.
pub(crate) fn own_id(ui: &Ui, salt: impl Hash + std::fmt::Debug) -> Id {
    let first = ui.make_persistent_id(salt);
    match repeat(ui, first) {
        0 => first,
        number => first.with(("repeat", number)),
    }
}

/// [`own_id`] as the salt to give a part that makes the id itself.
pub(crate) fn own_salt(ui: &Ui, salt: impl Hash + std::fmt::Debug) -> IdSalt {
    let first = IdSalt::new(salt);
    match repeat(ui, ui.make_persistent_id(first)) {
        0 => first,
        number => IdSalt::new((first, "repeat", number)),
    }
}

/// How many widgets asked for `id` before this one in this pass. What is drawn unseen, to be
/// measured, counts by itself, so it moves no number of what shows.
fn repeat(ui: &Ui, id: Id) -> u32 {
    let ctx = ui.ctx();
    let store = ctx.plugin_or_default::<Store>();
    let mut store = store.lock();
    let (viewport, pass) = store.now(ctx);
    let named = store.named.entry((viewport, id, ui.is_visible()));
    let (last, count) = named.or_insert((pass, 0));
    if *last != pass {
        (*last, *count) = (pass, 0);
    }
    let number = *count;
    *count += 1;
    number
}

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

/// How long a kept value may go unasked for.
#[derive(Clone, Copy)]
enum Life {
    /// [`memo`]'s results go with the first pass of their window that does not ask for them.
    AtOnce,
    /// [`recall_drawn`] state outlives the last pass that asked for it by some passes.
    Lingers,
}

impl Life {
    /// How many passes of its window a value may go without being asked for.
    const fn passes(self) -> u64 {
        match self {
            Self::AtOnce => 1,
            Self::Lingers => 64,
        }
    }
}

/// What a widget keeps while it is drawn: the inputs' hash it was computed from (0 for state that
/// has none), and the window and pass that last asked for it.
struct Slot {
    viewport: ViewportId,
    used: u64,
    key: u64,
    value: Box<dyn Any + Send + Sync>,
}

/// Slots by the widget's id and the value's type: one table for every type, so it is compiled once.
type Slots = HashMap<(Id, TypeId), Slot>;

/// Every slot of the application. A slot's age counts the passes of its own window:
/// a window at rest draws none while another animates, and what it shows stays (RC-MOTION-1.8).
/// egui's own caches are swept after the pass of any window, without saying which.
#[derive(Default)]
struct Store {
    memos: Slots,
    drawn: Slots,
    /// The pass in which a widget of each name last drew and how many did ([`own_id`]).
    named: HashMap<(ViewportId, Id, bool), (u64, u32)>,
    /// The windows drawing now and the pass each is in: several while one draws another inside it.
    passes: Vec<(ViewportId, u64)>,
}

impl Store {
    fn now(&self, ctx: &Context) -> (ViewportId, u64) {
        let now = self.passes.last().copied();
        now.unwrap_or_else(|| (ctx.viewport_id(), ctx.cumulative_pass_nr()))
    }

    fn slots(&mut self, life: Life) -> &mut Slots {
        match life {
            Life::AtOnce => &mut self.memos,
            Life::Lingers => &mut self.drawn,
        }
    }
}

impl egui::Plugin for Store {
    fn debug_name(&self) -> &'static str {
        "rusty-components/memory"
    }

    fn on_begin_pass(&mut self, ui: &mut Ui) {
        self.passes
            .push((ui.ctx().viewport_id(), ui.ctx().cumulative_pass_nr()));
    }

    /// Frees what no widget asks for any more.
    fn on_end_pass(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx();
        let (viewport, pass) = self.now(ctx);
        self.passes.pop();
        let is_open = |viewport| ctx.input(|input| input.raw.viewports.contains_key(&viewport));
        self.named.retain(|(window, ..), (last, _)| {
            if *window == viewport {
                *last == pass
            } else {
                is_open(*window)
            }
        });
        for life in [Life::AtOnce, Life::Lingers] {
            // Every pass for a memo, now and then for what lingers.
            if !pass.is_multiple_of(life.passes()) {
                continue;
            }
            self.slots(life).retain(|_, slot| {
                if slot.viewport == viewport {
                    pass.saturating_sub(slot.used) < life.passes()
                } else {
                    is_open(slot.viewport)
                }
            });
        }
    }
}

/// Runs `with` on the slots of one life, with the window and pass that ask.
fn slots(ctx: &Context, life: Life, with: &mut dyn FnMut(&mut Slots, (ViewportId, u64))) {
    let store = ctx.plugin_or_default::<Store>();
    let mut store = store.lock();
    let now = store.now(ctx);
    with(store.slots(life), now);
}

/// The value under `id` when it was kept for inputs hashing to `key`, marked as asked for in this pass.
fn recall_slot<V>(ctx: &Context, life: Life, id: Id, key: u64) -> Option<V>
where
    V: 'static + Clone + Send + Sync,
{
    let mut found = None;
    read_slot(ctx, life, (id, TypeId::of::<V>()), key, &mut |value| {
        found = value.downcast_ref::<V>().cloned();
    });
    found
}

/// Hands `read` the value in the slot at `place` when it was kept under `key`, and marks it as asked for.
fn read_slot(
    ctx: &Context,
    life: Life,
    place: (Id, TypeId),
    key: u64,
    read: &mut dyn FnMut(&(dyn Any + Send + Sync)),
) {
    slots(ctx, life, &mut |slots, now| {
        if let Some(slot) = slots.get_mut(&place)
            && slot.key == key
        {
            (slot.viewport, slot.used) = now;
            read(&*slot.value);
        }
    });
}

fn keep_slot<V>(ctx: &Context, life: Life, id: Id, key: u64, value: V)
where
    V: 'static + Send + Sync,
{
    set_slot(
        ctx,
        life,
        (id, TypeId::of::<V>()),
        key,
        Some(Box::new(value)),
    );
}

/// Keeps `value` in the slot at `place`, or frees the slot.
fn set_slot(
    ctx: &Context,
    life: Life,
    place: (Id, TypeId),
    key: u64,
    mut value: Option<Box<dyn Any + Send + Sync>>,
) {
    slots(ctx, life, &mut |slots, (viewport, used)| {
        if let Some(value) = value.take() {
            let slot = Slot {
                viewport,
                used,
                key,
                value,
            };
            slots.insert(place, slot);
        } else {
            slots.remove(&place);
        }
    });
}

/// How many values of type `V` are kept.
#[cfg(test)]
fn count<V: 'static>(ctx: &Context, life: Life) -> usize {
    let mut count = 0;
    slots(ctx, life, &mut |slots, _| {
        count = slots
            .keys()
            .filter(|(_, kind)| *kind == TypeId::of::<V>())
            .count();
    });
    count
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
    recall_slot(ctx, Life::AtOnce, id, key)
}

/// Keeps `value` as the [`memo`] result under `id`, computed from inputs hashing to `key`.
pub(crate) fn remember<V>(ctx: &Context, id: Id, key: u64, value: V)
where
    V: 'static + Send + Sync,
{
    keep_slot(ctx, Life::AtOnce, id, key, value);
}

/// The state [`keep_drawn`] keeps under `id` while the part it belongs to is drawn: freed some
/// passes of its window after the last one that asked for it, where [`store`]d state would stay for
/// good (egui frees none). For what a part that comes back may start afresh, such as a transition.
pub(crate) fn recall_drawn<V>(ctx: &Context, id: Id) -> Option<V>
where
    V: 'static + Clone + Send + Sync,
{
    recall_slot(ctx, Life::Lingers, id, 0)
}

/// Keeps `value` under `id` for [`recall_drawn`].
pub(crate) fn keep_drawn<V>(ctx: &Context, id: Id, value: V)
where
    V: 'static + Send + Sync,
{
    keep_slot(ctx, Life::Lingers, id, 0, value);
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
    set_slot(ctx, Life::Lingers, (id, TypeId::of::<V>()), 0, None);
}

/// How many [`memo`] results of type `V` are kept.
#[cfg(test)]
pub(crate) fn held<V: 'static + Send + Sync>(ctx: &Context) -> usize {
    count::<V>(ctx, Life::AtOnce)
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

    // RC-MOTION-1.8: a window at rest keeps what it shows while another one draws, and gives it up
    // after passes of its own without it, or once it is closed.
    #[test]
    fn another_window_ages_nothing() {
        let ctx = Context::default();
        ctx.set_embed_viewports(false);
        let resting = ViewportId::from_hash_of("resting");
        let id = Id::unique("part");
        let run = |viewport_id, windows: &[ViewportId], keep: bool| {
            let viewports = windows
                .iter()
                .map(|id| (*id, egui::ViewportInfo::default()));
            let input = egui::RawInput {
                viewport_id,
                viewports: viewports.collect(),
                ..egui::RawInput::default()
            };
            let mut output = ctx.run_ui(input, |ui| {
                if viewport_id == ViewportId::ROOT {
                    let builder = egui::ViewportBuilder::default();
                    ui.ctx().show_viewport_deferred(resting, builder, |_, _| {});
                } else if keep {
                    remember(ui.ctx(), id, 1, 1_u8);
                    keep_drawn(ui.ctx(), id, 2_u8);
                }
            });
            output.textures_delta.clear();
        };
        let kept = || [held::<u8>(&ctx), count::<u8>(&ctx, Life::Lingers)];
        let both = [ViewportId::ROOT, resting];
        run(ViewportId::ROOT, &both, false);
        run(resting, &both, true);
        for _ in 0..200 {
            run(ViewportId::ROOT, &both, false);
        }
        assert_eq!(kept(), [1, 1], "the other window ages nothing");
        run(resting, &both, false);
        assert_eq!(kept(), [0, 1], "its own next pass frees the memo alone");
        for _ in 0..200 {
            run(resting, &both, false);
        }
        assert_eq!(kept(), [0, 0]);
        run(resting, &both, true);
        for _ in 0..200 {
            run(ViewportId::ROOT, &[ViewportId::ROOT], false);
        }
        assert_eq!(kept(), [0, 0], "a closed window keeps nothing");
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
