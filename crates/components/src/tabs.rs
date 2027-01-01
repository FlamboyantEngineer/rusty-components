//! Tabs: a row of tabs over the selected tab's panel. Tabs can reorder by dragging and from the
//! keyboard, and close by their close mark, Delete or their menu (`specs/CHOICE.md`, RC-TABS).

pub(crate) mod salts;

use std::sync::Arc;

use egui::{
    Align, Align2, CornerRadius, CursorIcon, Key, Layout, Rect, Response, Role, ScrollArea, Sense,
    Stroke, StrokeKind, Ui, UiBuilder, Vec2, Widget, WidgetText, accesskit::Action, pos2,
    scroll_area::ScrollBarVisibility, vec2,
};
use rusty_theme::{Flavor, Size, Theme, Weight};

use self::salts::Salt;
use crate::common::memory;
use crate::common::reveal::RevealingScroll as _;
use crate::common::rove::{Group, focus_clicked};
use crate::common::{Tone, keys::plain_removal_pressed, setters};
use crate::fit::Arrows;
use crate::{
    DropPosition, Glyph, StatusDot,
    common::{
        drag_dropped, focus_visible, galley, paint_focus_halo, paint_focus_inset,
        reorder::alt_step, touch,
    },
    menu::{Menu, MenuItem, context_menu_opened},
    strings,
    text::{Badge, BadgeVariant},
    tooltip::tooltip,
};

/// The widest a tab that closes gets, its icon, count and close mark included (RC-TABS-3.7).
const CLOSABLE_MAX_WIDTH: f32 = 240.0;

/// What stays of a cut label where icons, counts and marks fill a narrow strip.
const LABEL_MIN_WIDTH: f32 = 24.0;

/// The tab the strip last scrolled to, and how wide the strip was then.
#[derive(Clone, Copy, PartialEq)]
struct Revealed {
    tab: egui::Id,
    width: f32,
}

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
    /// The tab itself: its close mark, a middle click, Delete, Backspace or Close in its menu.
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
    statuses: Vec<Option<StatusDot>>,
    counts: Vec<u32>,
    count_tones: Vec<Tone>,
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
            statuses: Vec::new(),
            counts: Vec::new(),
            count_tones: Vec::new(),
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

    setters! {
        /// Names the tab list for assistive technology (`TabsList`'s `aria-label`, RC-TABS-1.11).
        label(label: impl Into<String>) = label.into();
        /// Small (30 px), medium (36 px) or large (42 px) tabs.
        size(size: Size) = size;
        /// A glyph before each tab's label, by position (`.ui-tabs__icon`, RC-TABS-1.3).
        icons(icons: Vec<Option<Glyph>>) = icons;
        /// Describes each tab to assistive technology, by position (RC-TABS-1.3).
        descriptions(descriptions: Vec<Option<String>>) = descriptions;
        /// A dot before each tab's icon and label, by position, such as one for unsaved changes. It
        /// stands in the tab's padding, so a dot that comes or goes moves nothing; its description
        /// follows the tab's own (RC-TABS-1.13).
        statuses(statuses: Vec<Option<StatusDot>>) = statuses;
        /// A count after each tab's label, by position, in a badge; zero shows nothing
        /// (`count`, RC-TABS-1.7).
        counts(counts: Vec<u32>) = counts;
        /// Count tones by position. A non-neutral tone gives the badge a solid fill.
        /// Neutral and omitted tones keep the subtle badge (RC-TABS-1.7).
        count_tones(tones: Vec<Tone>) = tones;
        /// Counts above `max` show as `<max>+`; 99 by default (`countMax`, RC-TABS-1.7).
        count_max(max: u32) = max;
        /// Disabled tabs, by position: dimmed, refused by presses and skipped by the arrow keys
        /// (`isDisabled`, RC-TABS-1.8).
        disabled(disabled: Vec<bool>) = disabled;
        /// Tabs drag to a new place and move with Alt+Left and Alt+Right, reported as
        /// [`TabsResponse::moved`] (`reorder`, RC-TABS-2). Off by default.
        reorder(reorder: bool) = reorder;
        /// Each tab draws a close mark, closes with a middle click, Delete or Backspace, and has a menu with Close,
        /// Close others and Close all, reported as [`TabsResponse::removal`] (`onRemoveTabs`,
        /// RC-TABS-3). Off by default.
        closable(closable: bool) = closable;
        /// Tabs that never close, by position (`isPinned`, RC-TABS-3.4): no close mark, and no
        /// close request names them.
        pinned(pinned: Vec<bool>) = pinned;
        /// Adds the caller's entries to each tab's menu, after the standard ones; gives every tab a
        /// menu even without [`Tabs::closable`] (`getMenuItems`, RC-TABS-3.3).
        menu(menu: impl FnMut(&mut Menu<'_>, &T) + 'a) = Some(Box::new(menu));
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
            statuses,
            counts,
            count_tones,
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
            statuses: &statuses,
            counts: &counts,
            count_tones: &count_tones,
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
            select_survivor(current, &items, &disabled, removal, &mut group);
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

/// Moves the selection off closing tabs: to the next tab that stays and is not disabled, else the
/// one before it (RC-TABS-3.5).
fn select_survivor<T: PartialEq + Clone>(
    current: &mut T,
    items: &[(T, WidgetText)],
    disabled: &[bool],
    removal: &TabRemoval<T>,
    group: &mut Response,
) {
    if !removal.keys.contains(current) {
        return;
    }
    let Some(at) = items.iter().position(|(value, _)| value == &*current) else {
        return;
    };
    let order: Vec<(usize, &T)> = items.iter().map(|(value, _)| value).enumerate().collect();
    let next = crate::fit::nearest(&order, at, |&(index, value)| {
        !removal.keys.contains(value) && !crate::common::flag(disabled, index)
    });
    if let Some(&(_, value)) = next {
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
    statuses: &'s [Option<StatusDot>],
    counts: &'s [u32],
    count_tones: &'s [Tone],
    count_max: u32,
    disabled: &'s [bool],
    reorder: bool,
    closable: bool,
    pinned: &'s [bool],
    has_extra: bool,
    salts: Option<Vec<Salt>>,
}

/// The measures of a strip of tabs, by its size and flavor.
#[derive(Clone, Copy)]
struct StripLook {
    /// The shadcn look: a muted pill with the selected tab raised as a chip (RC-TABS-1.12).
    pill: bool,
    /// The list's padding.
    inset: f32,
    /// A tab's height and side padding.
    height: f32,
    padding: f32,
    font_size: f32,
}

impl StripLook {
    fn new(size: Size, theme: &Theme) -> Self {
        let tokens = theme.tokens;
        let (height, padding, font_size) = match size {
            Size::Xs | Size::Sm => (30.0, 10.0, tokens.font_size_sm),
            Size::Md => (36.0, 12.0, tokens.font_size_md),
            Size::Lg => (42.0, 16.0, tokens.font_size),
        };
        match theme.flavor {
            Flavor::Reference => Self {
                pill: false,
                inset: 0.0,
                height,
                padding,
                font_size,
            },
            // labs/shadcn/tabs.css: `.ui-tabs__list { height: control; padding: 3px }`, a tab 7 px
            // lower than the control, its `padding: 2px 6px` (8 at lg) inside a 1 px border.
            Flavor::Shadcn => Self {
                pill: true,
                inset: 3.0,
                height: size.control_height(tokens) - 7.0,
                padding: if size == Size::Lg { 9.0 } else { 7.0 },
                font_size,
            },
        }
    }

    /// The painter of a tab: in the pill it reaches into the list's padding, to its `bounds`.
    fn painter(self, ui: &Ui, bounds: Rect) -> egui::Painter {
        if self.pill {
            ui.painter().with_clip_rect(bounds)
        } else {
            ui.painter().clone()
        }
    }

    /// What lies under a tab's label: the chip of the selected one in the pill, else the wash of a
    /// hovered one.
    fn paint_ground(
        self,
        painter: &egui::Painter,
        theme: &Theme,
        rect: Rect,
        (selected, washed, enabled): (bool, bool, bool),
    ) {
        if self.pill && selected {
            paint_chip(painter, theme, rect, enabled);
        } else if !self.pill && washed {
            painter.rect_filled(rect, CornerRadius::ZERO, theme.hover());
        }
    }

    /// The ring of the tab with keyboard focus.
    fn paint_focus(self, painter: &egui::Painter, theme: &Theme, response: &Response) {
        if !focus_visible(response) {
            return;
        }
        if self.pill {
            paint_focus_halo(painter, response.rect, chip_corner(theme), theme);
        } else {
            paint_focus_inset(painter, response.rect, CornerRadius::ZERO, theme);
        }
    }
}

impl Strip<'_> {
    /// Each tab's id under the strip's own `group`, by its salt and not its place (RC-TABS-1.9).
    fn ids(&self, ui: &Ui, group: egui::Id) -> Vec<egui::Id> {
        let salts = self.salts.clone().unwrap_or_else(|| {
            let kept = group.with("salts");
            let labels: Vec<&str> = self.labels.iter().map(|label| label.text()).collect();
            let mut last: Vec<(String, Salt)> = memory::load(ui.ctx(), kept).unwrap_or_default();
            let salts = salts::by_label(&mut last, &labels);
            memory::store(ui.ctx(), kept, last);
            salts
        });
        salts.iter().map(|salt| group.with(("tab", salt))).collect()
    }

    fn is_disabled(&self, index: usize) -> bool {
        crate::common::flag(self.disabled, index)
    }

    /// How much of each tab its padding, icon, count and close mark take beside its label.
    fn around_labels(&self, ui: &Ui, padding: f32, mark_room: f32) -> Vec<f32> {
        let icon_side = Theme::of(ui).tokens.icon_size_lg;
        (0..self.labels.len())
            .map(|index| {
                let icon_room = if self.icons.get(index).copied().flatten().is_some() {
                    icon_side + 6.0
                } else {
                    0.0
                };
                let close = if self.closes(index) { mark_room } else { 0.0 };
                // .ui-tabs__count after the label, 6 px apart.
                let count = self
                    .count(index)
                    .map_or(0.0, |badge| 6.0 + badge.desired_size(ui).x);
                icon_room + count + close + padding * 2.0
            })
            .collect()
    }

    /// A tab's label at the weight of a selected one, which sets the tab's width. Tabs that close
    /// are named by what the reader opened, so there a long name is cut (RC-TABS-3.7).
    fn reserved(
        &self,
        ui: &Ui,
        label: &WidgetText,
        font: egui::FontId,
        view: f32,
        around: f32,
    ) -> Arc<egui::Galley> {
        if !self.closable {
            return galley(ui, label.clone(), font);
        }
        let most = (CLOSABLE_MAX_WIDTH.min(view) - around).max(LABEL_MIN_WIDTH);
        cut_label(ui, label, font, most)
    }

    /// What describes the tab at `index`: the caller's description, then its status.
    fn description(&self, index: usize, status: Option<&StatusDot>) -> Option<String> {
        let own = self.descriptions.get(index).and_then(Option::as_deref);
        let parts: Vec<&str> = own
            .into_iter()
            .chain(status.map(|status| status.description.as_str()))
            .filter(|part| !part.is_empty())
            .collect();
        (!parts.is_empty()).then(|| parts.join(", "))
    }

    /// The badge after the tab's label, if it shows a count.
    fn count(&self, index: usize) -> Option<Badge> {
        let count = self.counts.get(index).copied().unwrap_or(0);
        (count > 0).then(|| {
            let tone = self.count_tones.get(index).copied().unwrap_or_default();
            let badge = Badge::count(count as usize)
                .max(self.count_max as usize)
                .size(Size::Sm);
            if tone == Tone::Neutral {
                badge
            } else {
                badge.tone(tone).variant(BadgeVariant::Solid)
            }
        })
    }

    /// Whether the tab at `index` can close: a pinned or disabled tab never does (RC-TABS-3.4).
    fn closes(&self, index: usize) -> bool {
        self.closable && !crate::common::flag(self.pinned, index) && !self.is_disabled(index)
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
        let moved = if reorder {
            self.alt_move(ui, index)
        } else {
            None
        };
        let deleted = closes && plain_removal_pressed(ui);
        let removal = if deleted {
            self.removal(TabRemovalKind::Close, index)
        } else {
            None
        };
        let menu = crate::menu::context_menu_shortcut(ui.ctx(), has_menu);
        let keys = Group {
            arrows: Arrows::Horizontal,
            wraps: true,
            ends: true,
        };
        let step = keys.target(ui, id, index, count, |at| !self.is_disabled(at));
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

    /// Alt+Left and Alt+Right move the focused tab at `index`; at either end the keys are claimed
    /// and nothing moves (RC-TABS-2.2).
    fn alt_move(&self, ui: &Ui, index: usize) -> Option<(usize, usize, DropPosition)> {
        let position = if alt_step(ui, Key::ArrowLeft, Key::ArrowRight)? {
            DropPosition::After
        } else {
            DropPosition::Before
        };
        self.tab_step(index, position)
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
        let look = StripLook::new(self.size, &theme);
        let StripLook {
            pill,
            inset,
            height,
            padding,
            font_size,
        } = look;
        // Each tab reserves its strong width, so selecting one never moves the others.
        let weight = if pill { Weight::Medium } else { Weight::Strong };
        // .ui-tabs__tab { gap: 6px } before .ui-tabs__remove { width: 16px; margin-inline-end: -4px }
        let mark_side = 16.0;
        let mark_room = 6.0 + mark_side - 4.0;
        // Lay the tabs out first: a drag reads every tab's place.
        let width = ui.available_width();
        let around = self.around_labels(ui, padding, mark_room);
        let strong: Vec<_> = self
            .labels
            .iter()
            .zip(&around)
            .map(|(label, around)| {
                let font = theme.font(font_size, weight);
                self.reserved(ui, label, font, width - inset * 2.0, *around)
            })
            .collect();
        let widths: Vec<f32> = strong
            .iter()
            .zip(&around)
            .map(|(label, around)| label.size().x + around)
            .collect();
        let total: f32 = widths.iter().sum();
        let size = if pill {
            // The list hugs its tabs: `align-self: flex-start; max-width: 100%`.
            vec2(
                (total + inset * 2.0).ceil().min(width),
                self.size.control_height(tokens),
            )
        } else {
            // `.ui-tabs__list { border-bottom: 1px }` lies under the tabs, outside their height.
            vec2(width, height + 1.0)
        };
        let (list, group) = ui.allocate_exact_size(size, Sense::hover());
        crate::common::access::info_labeled(&group, Role::TabList, ui.is_enabled(), self.name);
        if pill {
            let corner = rusty_theme::radius(tokens.radius);
            ui.painter().rect_filled(list, corner, theme.surface());
        } else {
            ui.painter().hline(
                list.x_range(),
                list.max.y - 0.5,
                Stroke::new(1.0, theme.border()),
            );
        }
        // Shadows and focus rings reach into the pill's padding.
        let bounds = ui.clip_rect().intersect(list);
        let view = list.shrink(inset);
        let count = self.labels.len();
        let enabled = ui.is_enabled();
        let ids = self.ids(ui, group.id);
        // Focus roves: the strip is one Tab stop, its focused tab, else the selected one, else the
        // first that is not disabled (UIC-TABS-2.1).
        let usable = |index: &usize| !self.is_disabled(*index);
        let focused = ui.memory(egui::Memory::focused);
        // Assistive technology may focus any tab; egui itself grants that to Tab stops only.
        let asked = ids.iter().enumerate().position(|(index, id)| {
            enabled && usable(&index) && crate::common::access::asked_focus(ui, *id)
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
        // Tabs that do not fit scroll sideways, by wheel or trackpad, without a bar (RC-TABS-1.4).
        let mut strip_ui = ui.new_child(
            UiBuilder::new()
                .id_salt(group.id.with("strip"))
                .accessibility_parent(group.id)
                .max_rect(view)
                .layout(Layout::left_to_right(Align::Min)),
        );
        // The vertical wheel scrolls the strip sideways too (UIC-TABS-2.4).
        strip_ui.style_mut().always_scroll_the_only_direction = true;
        let strip = ScrollArea::horizontal()
            .id_salt(group.id.with("scroll"))
            .scroll_bar_visibility(ScrollBarVisibility::AlwaysHidden)
            .show_revealing(&mut strip_ui, |ui| {
                let (inner, _) =
                    ui.allocate_exact_size(vec2(total.max(view.width()), height), Sense::hover());
                let mut x = inner.min.x;
                let rects: Vec<Rect> = widths
                    .iter()
                    .map(|width| {
                        let rect = Rect::from_min_size(pos2(x, inner.min.y), vec2(*width, height));
                        x += width;
                        rect
                    })
                    .collect();
                // Reveal the selected tab when the selection changes, and on the first pass; and
                // the least way when the strip's width changes, which may leave it outside.
                let revealed = group.id.with("revealed");
                if let Some(selected) = selected_index
                    && let (Some(&id), Some(&rect)) = (ids.get(selected), rects.get(selected))
                {
                    let now = Revealed {
                        tab: id,
                        width: view.width(),
                    };
                    let before = memory::load::<Revealed>(ui.ctx(), revealed);
                    if before != Some(now) {
                        let moved = before.is_none_or(|before| before.tab != id);
                        ui.scroll_to_rect(rect, moved.then_some(Align::Center));
                        memory::store(ui.ctx(), revealed, now);
                    }
                }
                let mut pick = None;
                let mut moved = None;
                let mut removal = None;
                let mut keyed_removal = false;
                let mut focus_next = None;
                let mut drag = None;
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
                    let status = self.statuses.get(index).and_then(Option::as_ref);
                    let description = self.description(index, status);
                    if enabled || description.is_some() {
                        describe_tab(
                            ui,
                            id,
                            description.as_deref(),
                            enabled,
                            [closes, reorder, has_menu],
                        );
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
                    // A middle click closes too, on the tab or on its mark (RC-TABS-3.6).
                    let middle = closes && response.middle_clicked();
                    if mark
                        .as_ref()
                        .is_some_and(|mark| mark.clicked() || mark.middle_clicked())
                        || middle
                    {
                        removal = self.removal(TabRemovalKind::Close, index);
                    }
                    focus_clicked(&response);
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
                        let chosen = context_menu_opened(&response, keyed_menu, |menu| {
                            tab_menu(menu, &facts, &mut extra, index)
                        });
                        menu_open = chosen.is_some();
                        match chosen.flatten() {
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
                    let mut painter = look.painter(ui, bounds);
                    // .ui-tabs__tab[data-dragging] { opacity: var(--ref-dragging-opacity) }
                    painter.multiply_opacity(if dragging {
                        tokens.dragging_opacity
                    } else {
                        1.0
                    });
                    let washed = hovered && !dragging;
                    look.paint_ground(&painter, &theme, rect, (selected, washed, enabled));
                    let color = tab_color(&theme, selected || hovered, enabled);
                    let strong = selected || pill;
                    let label = tab_label(ui, &theme, (*label_text, reserved), font_size, strong);
                    let icon = self.icons.get(index).copied().flatten();
                    // .ui-tabs__icon is an Icon of 1rem; margin-inline-end: 6px.
                    let icon_room = icon.map_or(0.0, |_| tokens.icon_size_lg + 6.0);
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
                                pos2(start.x + tokens.icon_size_lg / 2.0, rect.center().y),
                                Vec2::splat(tokens.icon_size_lg),
                            ),
                            color,
                        );
                    }
                    if let Some(status) = status {
                        // In the middle of the tab's padding, which is wider than the dot.
                        let center = pos2(rect.min.x + padding / 2.0, rect.center().y);
                        status.show(ui, &painter, center, id.with("status"));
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
                    look.paint_focus(&painter, &theme, &response);
                    if reserved.elided && !menu_open && !dragging {
                        let _ = tooltip(response, label_text.text());
                    }
                }
                let marked = selected_index.filter(|index| !pill && *index < rects.len());
                paint_tab_indicator(ui, group.id, marked, &rects, &theme);
                if let Some((index, dropped)) = drag {
                    ui.ctx().set_cursor_icon(if dropped {
                        CursorIcon::Default
                    } else {
                        CursorIcon::Grabbing
                    });
                    // A lifted finger ends the pointer in the frame it drops the tab, which clears
                    // the latest position but not the one interacted at.
                    let spot = crate::common::layer::interact_pos(ui)
                        .filter(|pointer| list.expand2(vec2(0.0, height / 2.0)).contains(*pointer))
                        .and_then(|pointer| beside(rects.iter().copied(), pointer.x));
                    let drop = spot.and_then(|(target, position, bar)| {
                        self.tab_move(index, target, position)
                            .map(|tab_move| (tab_move, bar))
                    });
                    if let Some((tab_move, bar)) = drop {
                        if dropped {
                            moved = Some(tab_move);
                        } else {
                            ui.painter()
                                .rect_filled(bar, CornerRadius::ZERO, theme.accent());
                        }
                    }
                }
                StripResponse {
                    response: group,
                    pick,
                    moved,
                    removal,
                    keyed_removal,
                    focus_next,
                    drag,
                    rects: rects.iter().map(|rect| rect.intersect(list)).collect(),
                    ids,
                }
            });
        // While the pointer is over a strip that scrolls, the wheel stays with it, even at its ends
        // (UIC-TABS-2.4).
        crate::common::hold_strip_wheel(ui, &strip, 0);
        strip.inner
    }
}

/// The tab of a row under `x`: its place among `rects`, the side of its middle a dropped tab lands
/// on and the accent bar on that edge (RC-TABS-2.1, RC-SPLIT-TABS-2.1).
pub(crate) fn beside(
    rects: impl Iterator<Item = Rect>,
    x: f32,
) -> Option<(usize, DropPosition, Rect)> {
    let (index, rect) = rects
        .enumerate()
        .find(|(_, rect)| rect.width() > 0.0 && rect.x_range().contains(x))?;
    // .ui-tabs__tab[data-drop-position] { box-shadow: inset 2px 0 0 accent }
    let (position, left) = if x < rect.center().x {
        (DropPosition::Before, rect.min.x)
    } else {
        (DropPosition::After, rect.max.x - 2.0)
    };
    let bar = Rect::from_min_size(pos2(left, rect.min.y), vec2(2.0, rect.height()));
    Some((index, position, bar))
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
/// `selected` is the selected tab, or `None` when no tab is marked; `rects` are the tabs as laid
/// out in this pass, so scrolling the strip or resizing a tab moves the bar with it at once.
fn paint_tab_indicator(
    ui: &Ui,
    id: egui::Id,
    selected: Option<usize>,
    rects: &[Rect],
    theme: &Theme,
) {
    let Some(index) = selected else {
        return;
    };
    // `.ui-tabs__indicator { bottom: -1px; height: 2px }`: the list scrolls (`overflow: auto
    // hidden`), which clips the pixel over its bottom border, so the bar shows as the tab's last
    // pixel row above the border.
    let bars: Vec<Rect> = rects
        .iter()
        .map(|rect| Rect::from_min_max(pos2(rect.min.x, rect.max.y - 1.0), rect.max))
        .collect();
    if let Some(bar) = crate::motion::slide_between(
        ui.ctx(),
        id.with("indicator"),
        &bars,
        index,
        theme.tokens.duration,
        crate::motion::Ease::Smooth,
    ) {
        ui.painter()
            .rect_filled(bar, CornerRadius::ZERO, theme.accent());
    }
}

/// `border-radius: calc(var(--ref-radius) - 2px)` of a tab in the shadcn look.
fn chip_corner(theme: &Theme) -> CornerRadius {
    rusty_theme::radius(theme.tokens.radius - 2.0)
}

/// The selected tab of the shadcn look: the page's color with `--ref-shadcn-shadow-sm`, or in the
/// dark a wash of the input color inside its border.
fn paint_chip(painter: &egui::Painter, theme: &Theme, rect: Rect, enabled: bool) {
    let corner = chip_corner(theme);
    // `0 1px 2px 0 oklch(0 0 0 / 0.05)`.
    let shadow = egui::Shadow {
        offset: [0, 1],
        blur: 2,
        spread: 0,
        color: egui::Color32::from_black_alpha(13),
    };
    painter.add(shadow.as_shape(rect, corner));
    let input = theme.tokens.field_border.color();
    let (fill, border) = if theme.dark {
        (input.gamma_multiply(0.3), input)
    } else {
        (theme.canvas(), egui::Color32::TRANSPARENT)
    };
    painter.rect(
        rect,
        corner,
        theme.faded(fill, enabled),
        Stroke::new(1.0, theme.faded(border, enabled)),
        StrokeKind::Inside,
    );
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

/// A tab's ink: the text while it is selected or hovered, else muted, or in the shadcn look
/// `color-mix(in oklab, var(--foreground) 60%, transparent)`; faded while disabled.
fn tab_color(theme: &Theme, strong: bool, enabled: bool) -> egui::Color32 {
    let color = match (strong, theme.flavor) {
        (true, _) => theme.text(),
        (false, Flavor::Reference) => theme.muted(),
        (false, Flavor::Shadcn) => theme.text().gamma_multiply(0.6),
    };
    theme.faded(color, enabled)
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

/// `text` on one line, cut with an ellipsis to `most`.
fn cut_label(ui: &Ui, text: &WidgetText, font: egui::FontId, most: f32) -> Arc<egui::Galley> {
    text.clone()
        .into_galley(ui, Some(egui::TextWrapMode::Truncate), most, font)
}

/// A tab's label: the selected tab's is laid out strong in advance (`reserved`), so the strip
/// keeps its width.
fn tab_label(
    ui: &Ui,
    theme: &Theme,
    (text, reserved): (&WidgetText, &Arc<egui::Galley>),
    font_size: f32,
    selected: bool,
) -> Arc<egui::Galley> {
    if selected {
        reserved.clone()
    } else if reserved.elided {
        let font = theme.font(font_size, Weight::Regular);
        cut_label(ui, text, font, reserved.size().x)
    } else {
        galley(ui, text.clone(), theme.font(font_size, Weight::Regular))
    }
}

/// Describes a tab to assistive technology: its description, that any tab takes focus, and the
/// keys that close it, move it and open its menu, where they do.
fn describe_tab(
    ui: &Ui,
    id: egui::Id,
    description: Option<&str>,
    enabled: bool,
    [closes, reorder, has_menu]: [bool; 3],
) {
    let any_shortcut = closes || reorder || has_menu;
    crate::common::access::accesskit_node(ui.ctx(), id, &mut |node| {
        if let Some(description) = description {
            node.set_description(description);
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
