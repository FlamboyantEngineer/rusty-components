//! Tabs: a row of tabs over the selected tab's panel. Tabs can reorder by dragging and from the
//! keyboard, and close by their close mark, Delete or their menu (`specs/CHOICE.md`, RC-TABS).

pub(crate) mod salts;

use egui::{
    Align, Align2, CornerRadius, CursorIcon, EventFilter, Key, Layout, Modifiers, Rect, Response,
    Role, ScrollArea, Sense, Stroke, Ui, UiBuilder, Vec2, Widget, WidgetText, accesskit::Action,
    pos2, scroll_area::ScrollBarVisibility, vec2,
};
use rusty_theme::{Size, Theme, Weight};

use self::salts::Salt;
use crate::common::reveal::RevealingScroll as _;
use crate::{
    DropPosition, Glyph,
    common::{drag_dropped, focus_visible, galley, paint_focus_inset, touch},
    menu::{Menu, MenuItem, keyed_context_menu},
    strings,
    text::Badge,
};

/// A tab's move (`reorder.onMove`, RC-TABS-2). The tabs never reorder themselves: the owner
/// applies the move and passes the tabs in their new order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TabMove<T> {
    /// The tab moved.
    pub key: T,
    /// The tab it lands beside.
    pub target: T,
    /// Before or after it, in reading order.
    pub position: DropPosition,
}

/// Which tabs a close request names (`TabRemoval.type`, RC-TABS-3).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TabRemovalKind {
    /// The tab itself: its close mark, Delete, Backspace or Close in its menu.
    Close,
    /// Every tab that can close but this one (Close others).
    CloseOthers,
    /// Every tab that can close (Close all).
    CloseAll,
}

/// A request to close tabs (`onRemoveTabs`, RC-TABS-3). The owner removes them; the tabs have
/// already moved the selection off them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TabRemoval<T> {
    /// What asked.
    pub kind: TabRemovalKind,
    /// The tab whose mark, key or menu asked.
    pub key: T,
    /// The tabs to close, in tab order.
    pub keys: Vec<T>,
}

/// What a pass of [`Tabs::show`] reports.
#[derive(Debug)]
pub struct TabsResponse<T> {
    /// The tab list's response; `changed()` when the selection changed.
    pub response: Response,
    /// A drop, Alt+Arrow or Move entry asked to move a tab.
    pub moved: Option<TabMove<T>>,
    /// A close mark, Delete or a Close entry asked to close tabs.
    pub removal: Option<TabRemoval<T>>,
    /// The tab being dragged this frame, while the tabs reorder: for a surface that also takes
    /// it elsewhere, such as another row of tabs (RC-SPLIT-TABS-2).
    pub dragging: Option<TabDrag<T>>,
    /// Each tab's place on screen, in tab order, for a surface that drops tabs beside them.
    pub tab_rects: Vec<Rect>,
    /// Each tab's own id, in tab order, which takes the keyboard focus.
    pub(crate) tab_ids: Vec<egui::Id>,
}

/// A tab being dragged (RC-SPLIT-TABS-2).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TabDrag<T> {
    /// The tab dragged.
    pub key: T,
    /// The pointer let go of it this frame.
    pub released: bool,
}

/// More entries for a tab's menu, after the standard ones.
type MenuExtra<'a, T> = Box<dyn FnMut(&mut Menu<'_>, &T) + 'a>;

/// [`MenuExtra`] by tab index, as the strip calls it.
type IndexMenu<'a> = dyn FnMut(&mut Menu<'_>, usize) + 'a;

/// A row of tabs with an underline under the selected one; the caller shows the selected tab's
/// panel below it (RC-TABS-1). Reordering and closing are opt-in (RC-TABS-2, RC-TABS-3).
#[must_use = "show it with `tabs.show(ui)` or add it with `ui.add(tabs)`"]
pub struct Tabs<'a, T: PartialEq + Clone> {
    current: &'a mut T,
    items: Vec<(T, WidgetText)>,
    label: String,
    size: Size,
    icons: Vec<Option<Glyph>>,
    descriptions: Vec<Option<String>>,
    counts: Vec<u32>,
    count_max: u32,
    disabled: Vec<bool>,
    reorder: bool,
    closable: bool,
    pinned: Vec<bool>,
    menu: Option<MenuExtra<'a, T>>,
    salts: Option<Vec<Salt>>,
}

/// What a tab's menu entry asks.
#[derive(Clone, Copy, PartialEq, Eq)]
enum MenuAction {
    Move(DropPosition),
    Close(TabRemovalKind),
}

/// The state a tab's standard menu entries read.
struct MenuFacts {
    reorder: bool,
    closable: bool,
    first: bool,
    last: bool,
    this_closes: bool,
    others_close: bool,
}

impl<'a, T: PartialEq + Clone> Tabs<'a, T> {
    /// Tabs for `tabs`, selecting into `current`.
    pub fn new<L: Into<WidgetText>>(
        current: &'a mut T,
        tabs: impl IntoIterator<Item = (T, L)>,
    ) -> Self {
        Self {
            current,
            items: tabs
                .into_iter()
                .map(|(value, label)| (value, label.into()))
                .collect(),
            label: String::new(),
            size: Size::Md,
            icons: Vec::new(),
            descriptions: Vec::new(),
            counts: Vec::new(),
            count_max: 99,
            disabled: Vec::new(),
            reorder: false,
            closable: false,
            pinned: Vec::new(),
            menu: None,
            salts: None,
        }
    }

    /// What tells each tab from the others across frames, by position, for a caller that can keep
    /// its keys; else [`salts::by_label`] tells them by their labels (RC-TABS-1.9).
    pub(crate) fn salts(mut self, salts: Vec<Salt>) -> Self {
        self.salts = Some(salts);
        self
    }

    /// Names the tab list for assistive technology (`TabsList`'s `aria-label`, RC-TABS-1.11).
    pub fn label(mut self, label: impl Into<String>) -> Self {
        self.label = label.into();
        self
    }

    /// Small (30 px), medium (36 px) or large (42 px) tabs.
    pub fn size(mut self, size: Size) -> Self {
        self.size = size;
        self
    }

    /// A glyph before each tab's label, by position (`.ui-tabs__icon`, RC-TABS-1.3).
    pub fn icons(mut self, icons: Vec<Option<Glyph>>) -> Self {
        self.icons = icons;
        self
    }

    /// Describes each tab to assistive technology, by position (RC-TABS-1.3).
    pub fn descriptions(mut self, descriptions: Vec<Option<String>>) -> Self {
        self.descriptions = descriptions;
        self
    }

    /// A count after each tab's label, by position, in a subtle badge; zero shows nothing
    /// (`count`, RC-TABS-1.7).
    pub fn counts(mut self, counts: Vec<u32>) -> Self {
        self.counts = counts;
        self
    }

    /// Counts above `max` show as `<max>+`; 99 by default (`countMax`, RC-TABS-1.7).
    pub fn count_max(mut self, max: u32) -> Self {
        self.count_max = max;
        self
    }

    /// Disabled tabs, by position: dimmed, refused by presses and skipped by the arrow keys
    /// (`isDisabled`, RC-TABS-1.8).
    pub fn disabled(mut self, disabled: Vec<bool>) -> Self {
        self.disabled = disabled;
        self
    }

    /// Tabs drag to a new place and move with Alt+Left and Alt+Right, reported as
    /// [`TabsResponse::moved`] (`reorder`, RC-TABS-2). Off by default.
    pub fn reorder(mut self, reorder: bool) -> Self {
        self.reorder = reorder;
        self
    }

    /// Each tab draws a close mark, closes with Delete or Backspace, and has a menu with Close,
    /// Close others and Close all, reported as [`TabsResponse::removal`] (`onRemoveTabs`,
    /// RC-TABS-3). Off by default.
    pub fn closable(mut self, closable: bool) -> Self {
        self.closable = closable;
        self
    }

    /// Tabs that never close, by position (`isPinned`, RC-TABS-3.4): no close mark, and no
    /// close request names them.
    pub fn pinned(mut self, pinned: Vec<bool>) -> Self {
        self.pinned = pinned;
        self
    }

    /// Adds the caller's entries to each tab's menu, after the standard ones; gives every tab a
    /// menu even without [`Tabs::closable`] (`getMenuItems`, RC-TABS-3.3).
    pub fn menu(mut self, menu: impl FnMut(&mut Menu<'_>, &T) + 'a) -> Self {
        self.menu = Some(Box::new(menu));
        self
    }

    /// Shows the tabs and reports what the reader asked of them.
    pub fn show(self, ui: &mut Ui) -> TabsResponse<T> {
        let Self {
            current,
            items,
            label,
            size,
            icons,
            descriptions,
            counts,
            count_max,
            disabled,
            reorder,
            closable,
            pinned,
            mut menu,
            salts,
        } = self;
        let selected = items.iter().position(|(value, _)| value == &*current);
        let labels: Vec<&WidgetText> = items.iter().map(|(_, label)| label).collect();
        let strip = Strip {
            name: &label,
            labels: &labels,
            size,
            icons: &icons,
            descriptions: &descriptions,
            counts: &counts,
            count_max,
            disabled: &disabled,
            reorder,
            closable,
            pinned: &pinned,
            has_extra: menu.is_some(),
            salts,
        };
        let values = &items;
        let mut extra = menu.as_mut().map(|menu| {
            move |entries: &mut Menu<'_>, index: usize| {
                if let Some((value, _)) = values.get(index) {
                    menu(entries, value);
                }
            }
        });
        let out = strip.show(
            ui,
            selected,
            extra.as_mut().map(|extra| -> &mut IndexMenu<'_> { extra }),
        );
        let StripResponse {
            response: mut group,
            pick,
            moved,
            removal,
            keyed_removal,
            mut focus_next,
            drag,
            rects,
            ids,
        } = out;
        let key = |index: usize| items.get(index).map(|(value, _)| value.clone());
        if let Some(index) = pick
            && let Some((value, _)) = items.get(index)
            && *current != *value
        {
            *current = value.clone();
            group.mark_changed();
        }
        let moved = moved.and_then(|(index, target, position)| {
            Some(TabMove {
                key: key(index)?,
                target: key(target)?,
                position,
            })
        });
        let removal = removal.and_then(|(kind, index, keys)| {
            Some(TabRemoval {
                kind,
                key: key(index)?,
                keys: keys.into_iter().filter_map(key).collect(),
            })
        });
        if let Some(removal) = &removal {
            select_survivor(current, &items, removal, &mut group);
            if keyed_removal {
                focus_next = items.iter().position(|(value, _)| value == current);
            }
        }
        if let Some(&next) = focus_next.and_then(|next| ids.get(next)) {
            ui.memory_mut(|memory| memory.request_focus(next));
        }
        TabsResponse {
            tab_ids: ids,
            response: group,
            moved,
            removal,
            dragging: drag.and_then(|(index, released)| {
                Some(TabDrag {
                    key: key(index)?,
                    released,
                })
            }),
            tab_rects: rects,
        }
    }
}

/// Moves the selection off closing tabs: to the next tab that stays, else the one before it
/// (RC-TABS-3.5).
fn select_survivor<T: PartialEq + Clone>(
    current: &mut T,
    items: &[(T, WidgetText)],
    removal: &TabRemoval<T>,
    group: &mut Response,
) {
    if !removal.keys.contains(current) {
        return;
    }
    let Some(at) = items.iter().position(|(value, _)| value == &*current) else {
        return;
    };
    let stays = |(value, _): &&(T, WidgetText)| !removal.keys.contains(value);
    let next = items
        .get(at..)
        .unwrap_or_default()
        .iter()
        .find(stays)
        .or_else(|| items.get(..at).unwrap_or_default().iter().rev().find(stays));
    if let Some((value, _)) = next {
        *current = value.clone();
        group.mark_changed();
    }
}

/// What a pass of the strip reports, by tab index.
struct StripResponse {
    response: Response,
    pick: Option<usize>,
    moved: Option<(usize, usize, DropPosition)>,
    removal: Option<(TabRemovalKind, usize, Vec<usize>)>,
    keyed_removal: bool,
    focus_next: Option<usize>,
    drag: Option<(usize, bool)>,
    rects: Vec<Rect>,
    ids: Vec<egui::Id>,
}

/// The tab strip's drawing and keys, shared by every tab value type: it works on indices and
/// the shell maps them back to values.
struct Strip<'s> {
    name: &'s str,
    labels: &'s [&'s WidgetText],
    size: Size,
    icons: &'s [Option<Glyph>],
    descriptions: &'s [Option<String>],
    counts: &'s [u32],
    count_max: u32,
    disabled: &'s [bool],
    reorder: bool,
    closable: bool,
    pinned: &'s [bool],
    has_extra: bool,
    salts: Option<Vec<Salt>>,
}

impl Strip<'_> {
    /// Each tab's id under the strip's own `group`, by its salt and not its place (RC-TABS-1.9).
    fn ids(&self, ui: &Ui, group: egui::Id) -> Vec<egui::Id> {
        let salts = self.salts.clone().unwrap_or_else(|| {
            let kept = group.with("salts");
            let labels: Vec<&str> = self.labels.iter().map(|label| label.text()).collect();
            let mut last: Vec<(String, Salt)> =
                ui.data(|data| data.get_temp(kept)).unwrap_or_default();
            let salts = salts::by_label(&mut last, &labels);
            ui.data_mut(|data| data.insert_temp(kept, last));
            salts
        });
        salts.iter().map(|salt| group.with(("tab", salt))).collect()
    }

    fn is_disabled(&self, index: usize) -> bool {
        self.disabled.get(index).copied().unwrap_or(false)
    }

    /// The badge after the tab's label, if it shows a count.
    fn count(&self, index: usize) -> Option<Badge> {
        let count = self.counts.get(index).copied().unwrap_or(0);
        (count > 0).then(|| {
            let text = if count > self.count_max {
                format!("{}+", self.count_max)
            } else {
                count.to_string()
            };
            Badge::new(text).size(Size::Sm)
        })
    }

    fn closes(&self, index: usize) -> bool {
        self.closable && !self.pinned.get(index).copied().unwrap_or(false)
    }

    fn has_menu(&self) -> bool {
        self.closable || self.has_extra
    }

    /// The close request `kind` from the tab at `index`, if it names any tab.
    fn removal(
        &self,
        kind: TabRemovalKind,
        index: usize,
    ) -> Option<(TabRemovalKind, usize, Vec<usize>)> {
        let keys: Vec<usize> = (0..self.labels.len())
            .filter(|&at| {
                self.closes(at)
                    && match kind {
                        TabRemovalKind::Close => at == index,
                        TabRemovalKind::CloseOthers => at != index,
                        TabRemovalKind::CloseAll => true,
                    }
            })
            .collect();
        (!keys.is_empty()).then_some((kind, index, keys))
    }

    /// The move of the tab at `index` beside `target`, unless it would stay where it is.
    fn tab_move(
        &self,
        index: usize,
        target: usize,
        position: DropPosition,
    ) -> Option<(usize, usize, DropPosition)> {
        let stays = target == index
            || (position == DropPosition::Before && target == index + 1)
            || (position == DropPosition::After && target + 1 == index);
        (!stays && target < self.labels.len()).then_some((index, target, position))
    }

    /// The keys on the focused tab `id` at `index`: Alt and the arrows move it, Delete closes it,
    /// Shift+F10 opens its menu, and the arrows, Home and End move to another, wrapping and
    /// passing over disabled tabs.
    fn focused_keys(
        &self,
        ui: &Ui,
        id: egui::Id,
        index: usize,
        (closes, reorder, has_menu): (bool, bool, bool),
    ) -> FocusedKeys {
        let count = self.labels.len();
        crate::common::rove::keep_arrows(ui.ctx(), id);
        ui.memory_mut(|memory| {
            memory.set_focus_lock_filter(
                id,
                EventFilter {
                    horizontal_arrows: true,
                    ..EventFilter::default()
                },
            );
        });
        let moved = if reorder {
            self.alt_move(ui, index, count)
        } else {
            None
        };
        let deleted = closes
            && ui.input_mut(|input| {
                input.consume_key(Modifiers::NONE, Key::Delete)
                    || input.consume_key(Modifiers::NONE, Key::Backspace)
            });
        let removal = if deleted {
            self.removal(TabRemovalKind::Close, index)
        } else {
            None
        };
        let menu = has_menu
            && ui.input_mut(|input| {
                input.consume_key(Modifiers::SHIFT, Key::F10)
                    || input.consume_key(Modifiers::NONE, Key::Menu)
            });
        let usable = |at: &usize| !self.is_disabled(*at);
        let step = ui.input(|input| {
            if input.modifiers.alt {
                None
            } else if input.key_pressed(Key::ArrowRight) {
                (1..count).map(|by| (index + by) % count).find(usable)
            } else if input.key_pressed(Key::ArrowLeft) {
                (1..count)
                    .map(|by| (index + count - by) % count)
                    .find(usable)
            } else if input.key_pressed(Key::Home) {
                (0..count).find(usable)
            } else if input.key_pressed(Key::End) {
                (0..count).rev().find(usable)
            } else {
                None
            }
        });
        FocusedKeys {
            moved,
            removal,
            menu,
            step,
        }
    }

    /// The move of the tab at `index` one place before or after itself.
    fn tab_step(
        &self,
        index: usize,
        position: DropPosition,
    ) -> Option<(usize, usize, DropPosition)> {
        let target = match position {
            DropPosition::Before => index.saturating_sub(1),
            DropPosition::After => index + 1,
        };
        self.tab_move(index, target, position)
    }

    /// Alt+Left and Alt+Right move the focused tab at `index` of `count`; at either end the keys
    /// are claimed and nothing moves (RC-TABS-2.2).
    fn alt_move(
        &self,
        ui: &Ui,
        index: usize,
        count: usize,
    ) -> Option<(usize, usize, DropPosition)> {
        let (back, forward) = ui.input_mut(|input| {
            (
                input.consume_key(Modifiers::ALT, Key::ArrowLeft),
                input.consume_key(Modifiers::ALT, Key::ArrowRight),
            )
        });
        if back && index > 0 {
            self.tab_move(index, index - 1, DropPosition::Before)
        } else if forward && index + 1 < count {
            self.tab_move(index, index + 1, DropPosition::After)
        } else {
            None
        }
    }

    /// Shows the strip and reports, by index, what the reader asked of it.
    fn show(
        &self,
        ui: &mut Ui,
        selected_index: Option<usize>,
        mut extra: Option<&mut IndexMenu<'_>>,
    ) -> StripResponse {
        let theme = Theme::of(ui);
        let tokens = theme.tokens;
        let (height, padding, font_size) = match self.size {
            Size::Xs | Size::Sm => (30.0, 10.0, tokens.font_size_sm),
            Size::Md => (36.0, 12.0, tokens.font_size_md),
            Size::Lg => (42.0, 16.0, tokens.font_size),
        };
        // Each tab reserves its strong width, so selecting one never moves the others.
        let strong: Vec<_> = self
            .labels
            .iter()
            .map(|label| galley(ui, (*label).clone(), theme.font(font_size, Weight::Strong)))
            .collect();
        let width = ui.available_width();
        // `.ui-tabs__list { border-bottom: 1px }` lies under the tabs, outside their height.
        let (list, group) = ui.allocate_exact_size(vec2(width, height + 1.0), Sense::hover());
        crate::common::access::info_labeled(&group, Role::TabList, ui.is_enabled(), self.name);
        ui.painter().hline(
            list.x_range(),
            list.max.y - 0.5,
            Stroke::new(1.0, theme.border()),
        );
        let count = self.labels.len();
        let enabled = ui.is_enabled();
        let ids = self.ids(ui, group.id);
        // Focus roves: the strip is one Tab stop, its focused tab, else the selected one, else the
        // first that is not disabled (UIC-TABS-2.1).
        let usable = |index: &usize| !self.is_disabled(*index);
        let focused = ui.memory(egui::Memory::focused);
        // Assistive technology may focus any tab; egui itself grants that to Tab stops only.
        let asked = ids.iter().enumerate().position(|(index, id)| {
            enabled
                && usable(&index)
                && ui.input(|input| input.has_accesskit_action_request(*id, Action::Focus))
        });
        if let Some(&asked) = asked.and_then(|asked| ids.get(asked)) {
            ui.memory_mut(|memory| memory.request_focus(asked));
        }
        let tab_stop = asked
            .or_else(|| ids.iter().position(|id| Some(*id) == focused))
            .or(selected_index)
            .filter(usable)
            .or_else(|| (0..count).find(usable));
        let reorder = self.reorder && enabled;
        // .ui-tabs__tab { gap: 6px } before .ui-tabs__remove { width: 16px; margin-inline-end: -4px }
        let mark_side = 16.0;
        let mark_room = 6.0 + mark_side - 4.0;
        // Lay the tabs out first: a drag reads every tab's place.
        let widths: Vec<f32> = strong
            .iter()
            .enumerate()
            .map(|(index, reserved)| {
                let icon_room = if self.icons.get(index).copied().flatten().is_some() {
                    tokens.icon_size_sm + 6.0
                } else {
                    0.0
                };
                let close = if self.closes(index) { mark_room } else { 0.0 };
                // .ui-tabs__count after the label, 6 px apart.
                let count = self
                    .count(index)
                    .map_or(0.0, |badge| 6.0 + badge.desired_size(ui).x);
                reserved.size().x + icon_room + count + close + padding * 2.0
            })
            .collect();
        let total: f32 = widths.iter().sum();
        // Tabs that do not fit scroll sideways, by wheel or trackpad, without a bar (RC-TABS-1.4).
        let mut strip_ui = ui.new_child(
            UiBuilder::new()
                .id_salt(group.id.with("strip"))
                .accessibility_parent(group.id)
                .max_rect(list)
                .layout(Layout::left_to_right(Align::Min)),
        );
        // The vertical wheel scrolls the strip sideways too (UIC-TABS-2.4).
        strip_ui.style_mut().always_scroll_the_only_direction = true;
        let strip = ScrollArea::horizontal()
            .id_salt(group.id.with("scroll"))
            .scroll_bar_visibility(ScrollBarVisibility::AlwaysHidden)
            .show_revealing(&mut strip_ui, |ui| {
                let (inner, _) =
                    ui.allocate_exact_size(vec2(total.max(list.width()), height), Sense::hover());
                let mut x = inner.min.x;
                let rects: Vec<Rect> = widths
                    .iter()
                    .map(|width| {
                        let rect = Rect::from_min_size(pos2(x, inner.min.y), vec2(*width, height));
                        x += width;
                        rect
                    })
                    .collect();
                // Reveal the selected tab when the selection changes, and on the first pass.
                let revealed = group.id.with("revealed");
                if let Some(selected) = selected_index
                    && let (Some(&id), Some(&rect)) = (ids.get(selected), rects.get(selected))
                    && ui.data(|data| data.get_temp::<egui::Id>(revealed)) != Some(id)
                {
                    ui.scroll_to_rect(rect, Some(Align::Center));
                    ui.data_mut(|data| data.insert_temp(revealed, id));
                }
                let mut pick = None;
                let mut moved = None;
                let mut removal = None;
                let mut keyed_removal = false;
                let mut focus_next = None;
                let mut drag = None;
                let mut selected_rect = None;
                for (index, (((label_text, reserved), &rect), &id)) in self
                    .labels
                    .iter()
                    .zip(&strong)
                    .zip(&rects)
                    .zip(&ids)
                    .enumerate()
                {
                    let enabled = enabled && !self.is_disabled(index);
                    let sense = tab_sense(ui, enabled, reorder, tab_stop == Some(index));
                    let response = crate::common::press::once(ui.interact(rect, id, sense));
                    let response = crate::common::drag::primary(response);
                    let selected = selected_index == Some(index);
                    crate::common::access::info_chosen(
                        &response,
                        Role::Tab,
                        enabled,
                        selected,
                        label_text.text(),
                    );
                    let closes = self.closes(index) && enabled;
                    let has_menu = self.has_menu() && enabled;
                    let description = self.descriptions.get(index).and_then(Option::as_ref);
                    if enabled || description.is_some() {
                        describe_tab(ui, id, description, enabled, [closes, reorder, has_menu]);
                    }
                    // The close mark sits over the tab, so a press on it never selects the tab. It is
                    // hidden from assistive technology: Delete does the same (RC-TABS-3.1).
                    let mark = closes.then(|| {
                        let mark_rect = Rect::from_center_size(
                            pos2(
                                rect.max.x - padding + 4.0 - mark_side / 2.0,
                                rect.center().y,
                            ),
                            Vec2::splat(mark_side),
                        );
                        // `Sense::click()` would also make it a Tab stop.
                        ui.interact(mark_rect, id.with("close"), Sense::CLICK)
                    });
                    if let Some(mark) = &mark
                        && mark.clicked()
                    {
                        removal = self.removal(TabRemovalKind::Close, index);
                    }
                    if response.clicked() {
                        pick = Some(index);
                    }
                    if response.secondary_clicked() && has_menu {
                        response.request_focus();
                    }
                    let mut keyed_menu = false;
                    if response.has_focus() && pick.is_none() {
                        let keys = self.focused_keys(ui, id, index, (closes, reorder, has_menu));
                        moved = keys.moved.or(moved);
                        if keys.removal.is_some() {
                            removal = keys.removal;
                            keyed_removal = true;
                        }
                        keyed_menu = keys.menu;
                        if let Some(next) = keys.step {
                            pick = Some(next);
                            // Asked for after the strip: a tab drawn later in this pass is not
                            // the Tab stop yet and would drop the focus.
                            focus_next = Some(next);
                        }
                    }
                    let mut menu_open = false;
                    if has_menu {
                        let facts = MenuFacts {
                            reorder,
                            closable: self.closable,
                            first: index == 0,
                            last: index + 1 == count,
                            this_closes: closes,
                            others_close: (0..count).any(|at| at != index && self.closes(at)),
                        };
                        let by_pointer = crate::menu::pointer_context_menu(&response, |menu| {
                            tab_menu(menu, &facts, &mut extra, index)
                        });
                        let by_keys = keyed_context_menu(&response, keyed_menu, |menu| {
                            tab_menu(menu, &facts, &mut extra, index)
                        });
                        menu_open = by_pointer.is_some() || by_keys.is_some();
                        match by_pointer.flatten().or(by_keys.flatten()) {
                            Some(MenuAction::Move(position)) => {
                                moved = self.tab_step(index, position);
                            }
                            Some(MenuAction::Close(kind)) => {
                                removal = self.removal(kind, index);
                                keyed_removal = true;
                            }
                            None => {}
                        }
                    }
                    // A long press opens the tab's menu where it has one, which moves it too.
                    if reorder && !has_menu {
                        let _ = touch::drag_started(ui, &response);
                    }
                    let dropped = drag_dropped(&response);
                    let dragged = reorder && (response.dragged() || dropped);
                    drag = drag.or(dragged.then_some((index, dropped)));
                    let dragging = reorder && response.dragged();
                    let hovered = enabled
                        && (response.hovered()
                            || mark.as_ref().is_some_and(Response::hovered)
                            || menu_open);
                    let mut painter = ui.painter().clone();
                    // .ui-tabs__tab[data-dragging] { opacity: var(--ref-dragging-opacity) }
                    painter.multiply_opacity(if dragging {
                        tokens.dragging_opacity
                    } else {
                        1.0
                    });
                    if hovered && !dragging {
                        painter.rect_filled(rect, CornerRadius::ZERO, theme.hover());
                    }
                    let color = tab_color(&theme, selected || hovered, enabled);
                    let label = tab_label(ui, &theme, (*label_text, reserved), font_size, selected);
                    let icon = self.icons.get(index).copied().flatten();
                    // .ui-tabs__icon { width: icon-size-sm; margin-inline-end: 6px }
                    let icon_room = icon.map_or(0.0, |_| tokens.icon_size_sm + 6.0);
                    let close_room = mark.as_ref().map_or(0.0, |_| mark_room);
                    // The icon and label centre in the room left of the close mark.
                    let room =
                        Rect::from_min_max(rect.min, pos2(rect.max.x - close_room, rect.max.y));
                    let badge = self.count(index);
                    let badge_size = badge.as_ref().map(|badge| badge.desired_size(ui));
                    let count_room = badge_size.map_or(0.0, |size| 6.0 + size.x);
                    let content = vec2(label.size().x + icon_room + count_room, label.size().y);
                    let start = Align2::CENTER_CENTER
                        .anchor_size(room.center(), content)
                        .min;
                    if let Some(icon) = icon {
                        icon.paint(
                            &painter,
                            Rect::from_center_size(
                                pos2(start.x + tokens.icon_size_sm / 2.0, rect.center().y),
                                Vec2::splat(tokens.icon_size_sm),
                            ),
                            color,
                        );
                    }
                    let label_width = label.size().x;
                    painter.galley(pos2(start.x + icon_room, start.y), label, color);
                    if let (Some(badge), Some(size)) = (badge, badge_size) {
                        let x = start.x + icon_room + label_width + 6.0;
                        badge.paint(
                            ui,
                            Rect::from_min_size(pos2(x, rect.center().y - size.y / 2.0), size),
                        );
                    }
                    if let Some(mark) = &mark {
                        paint_close_mark(&painter, &theme, mark);
                    }
                    selected_rect = selected_rect.or(selected.then_some(rect));
                    if focus_visible(&response) {
                        paint_focus_inset(&painter, rect, CornerRadius::ZERO, &theme);
                    }
                }
                paint_tab_indicator(ui, group.id, selected_rect, inner.min, &theme);
                if let Some((index, dropped)) = drag {
                    ui.ctx().set_cursor_icon(if dropped {
                        CursorIcon::Default
                    } else {
                        CursorIcon::Grabbing
                    });
                    // A lifted finger ends the pointer in the frame it drops the tab, which clears
                    // the latest position but not the one interacted at.
                    let spot = ui
                        .input(|input| input.pointer.interact_pos())
                        .filter(|pointer| list.expand2(vec2(0.0, height / 2.0)).contains(*pointer))
                        .and_then(|pointer| {
                            let (target, hit) = rects
                                .iter()
                                .enumerate()
                                .find(|(_, rect)| rect.x_range().contains(pointer.x))?;
                            let position = if pointer.x < hit.center().x {
                                DropPosition::Before
                            } else {
                                DropPosition::After
                            };
                            Some((target, position))
                        });
                    let drop = spot.and_then(|(target, position)| {
                        self.tab_move(index, target, position)
                            .map(|tab_move| (target, position, tab_move))
                    });
                    if let Some((target, position, tab_move)) = drop {
                        if dropped {
                            moved = Some(tab_move);
                        } else if let Some(&edge) = rects.get(target) {
                            // .ui-tabs__tab[data-drop-position] { box-shadow: inset 2px 0 0 accent }
                            let bar = match position {
                                DropPosition::Before => {
                                    Rect::from_min_max(edge.min, pos2(edge.min.x + 2.0, edge.max.y))
                                }
                                DropPosition::After => {
                                    Rect::from_min_max(pos2(edge.max.x - 2.0, edge.min.y), edge.max)
                                }
                            };
                            ui.painter()
                                .rect_filled(bar, CornerRadius::ZERO, theme.accent());
                        }
                    }
                }
                let visible = rects.iter().map(|rect| rect.intersect(list)).collect();
                (
                    pick,
                    moved,
                    removal,
                    keyed_removal,
                    focus_next,
                    drag,
                    visible,
                )
            });
        // While the pointer is over a strip that scrolls, the wheel stays with it, even at its ends
        // (UIC-TABS-2.4).
        crate::common::hold_strip_wheel(ui, &strip, 0);
        let (pick, moved, removal, keyed_removal, focus_next, drag, rects) = strip.inner;
        StripResponse {
            response: group,
            pick,
            moved,
            removal,
            keyed_removal,
            focus_next,
            drag,
            rects,
            ids,
        }
    }
}

/// The standard entries of a tab's menu, then the caller's (RC-TABS-3.3).
fn tab_menu(
    menu: &mut Menu<'_>,
    facts: &MenuFacts,
    extra: &mut Option<&mut IndexMenu<'_>>,
    index: usize,
) -> Option<MenuAction> {
    let mut action = None;
    if facts.reorder {
        if menu
            .add(
                MenuItem::new(strings::MOVE_LEFT)
                    .glyph(Glyph::ArrowLeft)
                    .enabled(!facts.first),
            )
            .clicked()
        {
            action = Some(MenuAction::Move(DropPosition::Before));
        }
        if menu
            .add(
                MenuItem::new(strings::MOVE_RIGHT)
                    .glyph(Glyph::ArrowRight)
                    .enabled(!facts.last),
            )
            .clicked()
        {
            action = Some(MenuAction::Move(DropPosition::After));
        }
    }
    if facts.closable {
        if facts.reorder {
            menu.separator();
        }
        let entries = [
            (
                TabRemovalKind::Close,
                strings::CLOSE,
                Some(Glyph::XMark),
                facts.this_closes,
            ),
            (
                TabRemovalKind::CloseOthers,
                strings::CLOSE_OTHER_TABS,
                None,
                facts.others_close,
            ),
            (
                TabRemovalKind::CloseAll,
                strings::CLOSE_ALL_TABS,
                None,
                facts.this_closes || facts.others_close,
            ),
        ];
        for (kind, label, glyph, on) in entries {
            let mut item = MenuItem::new(label).enabled(on);
            if let Some(glyph) = glyph {
                item = item.glyph(glyph);
            }
            if menu.add(item).clicked() {
                action = Some(MenuAction::Close(kind));
            }
        }
    }
    if let Some(extra) = extra {
        if facts.reorder || facts.closable {
            menu.separator();
        }
        extra(menu, index);
    }
    action
}

impl<T: PartialEq + Clone> Widget for Tabs<'_, T> {
    fn ui(self, ui: &mut Ui) -> Response {
        self.show(ui).response
    }
}

/// The selected tab's 2 px accent bar, sliding from the tab selected before over
/// `--ref-duration` (`.ui-tabs__indicator { transition: translate, width }`, RC-TABS-1.6).
/// `selected` is the selected tab's rect, or `None` when no tab is selected; `origin` is the
/// strip's scrolled start, so scrolling moves the bar with its tab instead of easing it.
fn paint_tab_indicator(
    ui: &Ui,
    id: egui::Id,
    selected: Option<Rect>,
    origin: egui::Pos2,
    theme: &Theme,
) {
    let Some(rect) = selected else {
        return;
    };
    // `.ui-tabs__indicator { bottom: -1px; height: 2px }`: the list scrolls (`overflow: auto
    // hidden`), which clips the pixel over its bottom border, so the bar shows as the tab's last
    // pixel row above the border.
    let target = Rect::from_min_max(pos2(rect.min.x, rect.max.y - 1.0), rect.max);
    let bar = crate::motion::tween_within(
        ui.ctx(),
        id.with("indicator"),
        target,
        origin,
        theme.tokens.duration,
        crate::motion::Ease::Smooth,
    );
    ui.painter()
        .rect_filled(bar, CornerRadius::ZERO, theme.accent());
}

/// How a tab takes the pointer: a disabled tab only shows it; the others press, drag when tabs
/// reorder, and the Tab stop takes focus.
fn tab_sense(ui: &Ui, enabled: bool, reorder: bool, tab_stop: bool) -> Sense {
    let sense = match (enabled, reorder) {
        (false, _) => Sense::hover(),
        (true, false) => Sense::CLICK,
        (true, true) => Sense::CLICK | touch::drag_sense(ui),
    };
    if enabled && tab_stop {
        sense | Sense::FOCUSABLE
    } else {
        sense
    }
}

/// A tab's ink: the text while it is selected or hovered, else muted; faded while disabled.
fn tab_color(theme: &Theme, strong: bool, enabled: bool) -> egui::Color32 {
    let color = if strong { theme.text() } else { theme.muted() };
    if enabled {
        color
    } else {
        theme.disabled(color)
    }
}

/// Paints a tab's close mark (`.ui-tabs__remove { color: muted; border-radius: sm } :hover {
/// background: pressed; color: text }`).
fn paint_close_mark(painter: &egui::Painter, theme: &Theme, mark: &Response) {
    let tokens = theme.tokens;
    let color = if mark.hovered() {
        painter.rect_filled(
            mark.rect,
            rusty_theme::radius(tokens.radius_sm),
            theme.pressed(),
        );
        theme.text()
    } else {
        theme.muted()
    };
    let glyph = Rect::from_center_size(mark.rect.center(), Vec2::splat(tokens.icon_size_sm));
    Glyph::XMark.paint(painter, glyph, color);
}

/// What the keys did on the focused tab.
struct FocusedKeys {
    moved: Option<(usize, usize, DropPosition)>,
    removal: Option<(TabRemovalKind, usize, Vec<usize>)>,
    /// Shift+F10 or the menu key asked for the tab's menu.
    menu: bool,
    /// The tab to select and focus.
    step: Option<usize>,
}

/// A tab's label: the selected tab's is laid out strong in advance (`reserved`), so the strip
/// keeps its width.
fn tab_label(
    ui: &Ui,
    theme: &Theme,
    (text, reserved): (&WidgetText, &std::sync::Arc<egui::Galley>),
    font_size: f32,
    selected: bool,
) -> std::sync::Arc<egui::Galley> {
    if selected {
        reserved.clone()
    } else {
        galley(ui, text.clone(), theme.font(font_size, Weight::Regular))
    }
}

/// Describes a tab to assistive technology: its description, that any tab takes focus, and the
/// keys that close it, move it and open its menu, where they do.
fn describe_tab(
    ui: &Ui,
    id: egui::Id,
    description: Option<&String>,
    enabled: bool,
    [closes, reorder, has_menu]: [bool; 3],
) {
    let any_shortcut = closes || reorder || has_menu;
    crate::common::access::accesskit_node(ui.ctx(), id, &mut |node| {
        if let Some(description) = description {
            node.set_description(description.clone());
        }
        // Any tab, not only the Tab stop.
        if enabled {
            node.add_action(Action::Focus);
        }
        if any_shortcut {
            let shortcuts = [
                (closes, "Delete"),
                (reorder, "Alt+ArrowLeft Alt+ArrowRight"),
                (has_menu, "Shift+F10"),
            ]
            .iter()
            .filter(|(on, _)| *on)
            .map(|(_, keys)| *keys)
            .collect::<Vec<_>>()
            .join(" ");
            node.set_keyboard_shortcut(shortcuts);
        }
    });
}
