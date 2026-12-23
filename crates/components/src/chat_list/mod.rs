//! Chat list: the conversations to open, as ui-components' `ChatList` (RC-CHAT-LIST): an
//! optional New chat row, search field and heading, one row per conversation and an optional
//! Load more row. One conversation is selected at a time; the rows are one tab stop that the
//! arrow keys move through, and the host's commands for a conversation live in its context
//! menu.

mod model;
mod row;

use egui::{
    Event, Id, IdSalt, Key, Modifiers, Rect, Response, Role, Sense, Shape, Ui, UiBuilder, pos2,
    vec2,
};
use rusty_theme::{Size, Theme, Weight};

pub use model::{
    ChatConversation, ChatConversationStatus, ChatListLoadingRows, ChatListParticipant,
};
use row::{MIN_HEIGHT, PAD_X, RowPaint, paint_row, row_height, row_label, time_text, veil};

use crate::common::reveal::RevealingScroll as _;
use crate::common::{focus_visible, paint_focus_inset};
use crate::relative_time::Clock;
use crate::text_match::{MatchOptions, TextMatchQuery, normalize_match_text};
use crate::{
    EmptyState, Glyph, ListLoading, Menu, SearchField, Skeleton, SkeletonShape, Spinner, strings,
};

/// `.ui-chat-list { padding: 8px }`.
const PADDING: f32 = 8.0;
/// `.ui-chat-list__header { gap: 8px; padding-bottom: 12px }`.
const HEADER_GAP: f32 = 8.0;
const HEADER_BOTTOM: f32 = 12.0;
/// `.ui-chat-list__new.ui-button { height: 36px; padding: 0 9px; gap: 10px }`.
const NEW_HEIGHT: f32 = 36.0;
const BUTTON_PAD: f32 = 9.0;
/// `.ui-chat-list__list { gap: 1px }`.
const ROW_GAP: f32 = 1.0;
/// Placeholder rows while the conversations load, and while more load.
const LOADING_ROWS: usize = 6;
const LOADING_MORE_ROWS: usize = 2;
/// A pause this long ends the letters typed to find a row.
const TYPEAHEAD_PAUSE: f64 = 1.0;

type ContextMenuFn<'a> = Box<dyn FnMut(&mut Menu<'_>, &ChatConversation) + 'a>;
type HasMenuFn<'a> = Box<dyn Fn(&ChatConversation) -> bool + 'a>;

/// What [`ChatList::show`] reports.
#[derive(Debug)]
pub struct ChatListResponse {
    /// The whole list.
    pub response: Response,
    /// The reader opened this conversation: a press, Enter or Space on its row.
    pub selected: Option<String>,
    /// The search text changed, with [`host_search`](ChatList::host_search).
    pub search: Option<String>,
    /// The New chat row was pressed.
    pub new_chat: bool,
    /// The Load more row was pressed.
    pub load_more: bool,
}

/// What the list keeps between frames.
#[derive(Clone, Debug, Default)]
struct State {
    /// The reader's choice while the host does not control the selection.
    selected: Option<String>,
    query: String,
    /// The row that is the list's tab stop: the one focused last.
    active: Option<String>,
    /// A row to focus this frame.
    focus: Option<String>,
    /// Focus moved by keys, so its ring shows.
    keyboard: bool,
    typed: String,
    typed_at: f64,
    /// Rows that fit the view, for Page Up and Page Down.
    page: usize,
    /// The Load more row had focus last frame.
    load_focused: bool,
    /// The row listed last when Load more was pressed.
    load_anchor: Option<String>,
}

/// A list of conversations to open (`ChatList`, RC-CHAT-LIST-1).
///
/// The host owns the conversations, the selection (or leaves it to the list) and what loads.
/// The list fills the space it is given and scrolls its rows.
#[must_use = "show it with `chat_list.show(ui)`"]
pub struct ChatList<'a> {
    id_salt: IdSalt,
    conversations: &'a [ChatConversation],
    /// The host's selection, once it controls it.
    controlled: bool,
    selected: Option<&'a str>,
    label: Option<String>,
    heading: Option<String>,
    show_search: bool,
    host_search: bool,
    new_chat: bool,
    load_more: bool,
    edge_fades: bool,
    loading: Option<ListLoading>,
    loading_rows: ChatListLoadingRows,
    empty_state: Option<String>,
    context_menu: Option<ContextMenuFn<'a>>,
    has_context_menu: Option<HasMenuFn<'a>>,
    now: f64,
    clock: Clock,
    fallback_after_days: u32,
    height: Option<f32>,
}

impl<'a> ChatList<'a> {
    /// A list of `conversations`, in that order, its state kept under `id_salt`.
    pub fn new(
        id_salt: impl std::hash::Hash + std::fmt::Debug,
        conversations: &'a [ChatConversation],
    ) -> Self {
        Self {
            id_salt: IdSalt::new(id_salt),
            conversations,
            controlled: false,
            selected: None,
            label: None,
            heading: None,
            show_search: false,
            host_search: false,
            new_chat: false,
            load_more: false,
            edge_fades: false,
            loading: None,
            loading_rows: ChatListLoadingRows::Titles,
            empty_state: None,
            context_menu: None,
            has_context_menu: None,
            now: 0.0,
            clock: Clock::Fixed(0),
            fallback_after_days: 7,
            height: None,
        }
    }

    /// The open conversation's id, controlled (`None` for none). Left out, the list keeps the
    /// reader's choice (RC-CHAT-LIST-4.1).
    pub fn selected(mut self, id: Option<&'a str>) -> Self {
        self.controlled = true;
        self.selected = id;
        self
    }

    /// Names the list, in place of its heading or "Conversations".
    pub fn label(mut self, label: impl Into<String>) -> Self {
        self.label = Some(label.into());
        self
    }

    /// A heading above the rows, such as "Recents", which names the list unless a label does.
    pub fn heading(mut self, heading: impl Into<String>) -> Self {
        self.heading = Some(heading.into());
        self
    }

    /// Shows the search field above the rows (RC-CHAT-LIST-6).
    pub fn show_search(mut self, show: bool) -> Self {
        self.show_search = show;
        self
    }

    /// The host searches: each change of the text is reported as
    /// [`ChatListResponse::search`] and the conversations show as given. Left out, the list
    /// keeps the conversations whose title or last message holds the text.
    pub fn host_search(mut self, host: bool) -> Self {
        self.host_search = host;
        self
    }

    /// Shows the New chat row; a press reports [`ChatListResponse::new_chat`].
    pub fn new_chat(mut self, show: bool) -> Self {
        self.new_chat = show;
        self
    }

    /// Shows a Load more row after the rows while more can load; a press reports
    /// [`ChatListResponse::load_more`]. Leave it off once nothing is left (RC-CHAT-LIST-11).
    pub fn load_more(mut self, more: bool) -> Self {
        self.load_more = more;
        self
    }

    /// Fades the last two rows toward the Load more row. Off by default.
    pub fn edge_fades(mut self, fades: bool) -> Self {
        self.edge_fades = fades;
        self
    }

    /// What is loading: `Loading` puts placeholder rows in place of the rows; `LoadingMore`
    /// adds two after them and keeps the Load more row pending (RC-CHAT-LIST-8).
    pub fn loading(mut self, loading: Option<ListLoading>) -> Self {
        self.loading = loading;
        self
    }

    /// The shape of the placeholder rows.
    pub fn loading_rows(mut self, rows: ChatListLoadingRows) -> Self {
        self.loading_rows = rows;
        self
    }

    /// What a list without conversations says, in place of "No conversations yet".
    pub fn empty_state(mut self, text: impl Into<String>) -> Self {
        self.empty_state = Some(text.into());
        self
    }

    /// The host's commands for a conversation, drawn into its context menu (RC-CHAT-LIST-12).
    pub fn context_menu(mut self, menu: impl FnMut(&mut Menu<'_>, &ChatConversation) + 'a) -> Self {
        self.context_menu = Some(Box::new(menu));
        self
    }

    /// Which conversations offer the menu; all of them by default.
    pub fn has_context_menu(mut self, has: impl Fn(&ChatConversation) -> bool + 'a) -> Self {
        self.has_context_menu = Some(Box::new(has));
        self
    }

    /// Now, in seconds since 1970, that the times read against.
    pub fn now(mut self, now: f64) -> Self {
        self.now = now;
        self
    }

    /// The reader's clock, this many minutes east of UTC.
    pub fn utc_offset_minutes(mut self, minutes: i32) -> Self {
        self.clock = Clock::Fixed(i64::from(minutes) * 60);
        self
    }

    /// The reader's time zone, in place of a fixed offset, so a time from the other half of the
    /// year keeps its own hour and day.
    pub fn time_zone(mut self, time_zone: jiff::tz::TimeZone) -> Self {
        self.clock = Clock::Zone(time_zone);
        self
    }

    /// Times older than this many days read as dates; 7 by default.
    pub fn fallback_after_days(mut self, days: u32) -> Self {
        self.fallback_after_days = days;
        self
    }

    /// The list's height; the space left by default.
    pub fn height(mut self, height: f32) -> Self {
        self.height = Some(height);
        self
    }

    fn has_menu(&self, conversation: &ChatConversation) -> bool {
        self.context_menu.is_some()
            && self
                .has_context_menu
                .as_ref()
                .is_none_or(|has| has(conversation))
    }
}

/// The conversations the search keeps: all of them while the host searches or the text is
/// blank; else those whose title or last message holds it, ignoring case and accents.
fn shown<'c>(
    conversations: &'c [ChatConversation],
    query: &str,
    host: bool,
) -> Vec<&'c ChatConversation> {
    let text = query.trim();
    if host || text.is_empty() {
        return conversations.iter().collect();
    }
    let options = MatchOptions {
        match_words: false,
        ignore_accents: true,
    };
    let needle = normalize_match_text(text, options);
    conversations
        .iter()
        .filter(|conversation| {
            normalize_match_text(&conversation.title, options).contains(&needle)
                || conversation
                    .last_message
                    .as_deref()
                    .is_some_and(|message| normalize_match_text(message, options).contains(&needle))
        })
        .collect()
}

/// A key's move through the rows.
#[derive(Clone, Copy)]
enum Step {
    Previous,
    Next,
    First,
    Last,
    PageUp,
    PageDown,
}

impl ChatList<'_> {
    /// Draws the list and reports what the reader did.
    pub fn show(self, ui: &mut Ui) -> ChatListResponse {
        crate::common::upright(ui, |ui| self.show_upright(ui))
    }

    /// [`Self::show`] in a layout that runs down from the top left.
    #[expect(
        clippy::wildcard_enum_match_arm,
        reason = "egui's input events: this reads only the ones it names, and egui adds more"
    )]
    fn show_upright(mut self, ui: &mut Ui) -> ChatListResponse {
        let theme = Theme::of(ui);
        let tokens = theme.tokens;
        let id = ui.make_persistent_id(self.id_salt);
        let mut state: State = ui.data(|data| data.get_temp(id)).unwrap_or_default();
        let mut out = ChatListResponse {
            response: ui.response(),
            selected: None,
            search: None,
            new_chat: false,
            load_more: false,
        };
        let width = ui.available_width();
        let height = self.height.unwrap_or_else(|| ui.available_height());
        let (outer, response) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
        out.response = response;
        // Narrower than its padding, a panel dragged closed leaves no room, not a negative one.
        let rect = outer.shrink(PADDING.min(outer.size().min_elem() / 2.0));
        let mut list = ui.new_child(
            UiBuilder::new()
                .id_salt(id.with("list"))
                .max_rect(rect)
                .layout(egui::Layout::top_down(egui::Align::Min)),
        );
        list.spacing_mut().item_spacing = vec2(0.0, 0.0);

        // The header: New chat, then the search field (RC-CHAT-LIST-7, RC-CHAT-LIST-6).
        if self.new_chat || self.show_search {
            if self.new_chat {
                let (button, _) =
                    list.allocate_exact_size(vec2(rect.width(), NEW_HEIGHT), Sense::hover());
                let pressed = row_button(
                    &list,
                    button,
                    id.with("new"),
                    Some(Glyph::Plus),
                    strings::NEW_CHAT,
                    theme.font(tokens.font_size, Weight::Medium),
                    theme.text(),
                    false,
                );
                out.new_chat = pressed;
            }
            if self.show_search {
                if self.new_chat {
                    list.add_space(HEADER_GAP);
                }
                let search = SearchField::new(strings::SEARCH_CONVERSATIONS, &mut state.query)
                    .placeholder(strings::SEARCH_CONVERSATIONS)
                    .size(Size::Sm)
                    .width(rect.width())
                    .id_salt(id.with("search"))
                    .show(&mut list);
                if search.changed && self.host_search {
                    out.search = Some(state.query.clone());
                }
            }
            list.add_space(HEADER_BOTTOM);
        }
        // Without its field the search filters nothing, whatever it held.
        let query = if self.show_search {
            state.query.clone()
        } else {
            String::new()
        };
        let marks = (!query.trim().is_empty()).then(|| TextMatchQuery::new(&query));
        let rows = shown(self.conversations, &query, self.host_search);
        let loading = self.loading == Some(ListLoading::Loading);
        let loading_more = self.loading == Some(ListLoading::LoadingMore);
        let selected = if self.controlled {
            self.selected.map(str::to_owned)
        } else {
            state.selected.clone()
        };
        let row_id = |key: &str| id.with(("row", key));
        let keys: Vec<&str> = if loading {
            Vec::new()
        } else {
            rows.iter().map(|c| c.id.as_str()).collect()
        };

        // Keys on the focused row (RC-CHAT-LIST-5, RC-CHAT-LIST-3.2).
        let focused = list.memory(egui::Memory::focused);
        let focused_index = keys.iter().position(|key| Some(row_id(key)) == focused);
        let mut keyed_menu = None;
        if let Some(index) = focused_index {
            let step = list.input_mut(|input| {
                // Alt+arrows belong to others.
                if input.modifiers.alt {
                    return None;
                }
                [
                    (Key::ArrowUp, Step::Previous),
                    (Key::ArrowDown, Step::Next),
                    (Key::Home, Step::First),
                    (Key::End, Step::Last),
                    (Key::PageUp, Step::PageUp),
                    (Key::PageDown, Step::PageDown),
                ]
                .into_iter()
                .find(|(key, _)| input.consume_key(Modifiers::NONE, *key))
                .map(|(_, step)| step)
            });
            let end = keys.len() - 1;
            let page = state.page.max(1);
            let target = step.map(|step| match step {
                Step::Previous => index.saturating_sub(1),
                Step::Next => (index + 1).min(end),
                Step::First => 0,
                Step::Last => end,
                Step::PageUp => index.saturating_sub(page),
                Step::PageDown => (index + page).min(end),
            });
            let typed: Vec<String> = list.input(|input| {
                input
                    .events
                    .iter()
                    .filter_map(|event| match event {
                        Event::Text(text) => Some(text.clone()),
                        _ => None,
                    })
                    .collect()
            });
            let now = list.input(|input| input.time);
            let mut found = None;
            if now - state.typed_at > TYPEAHEAD_PAUSE {
                state.typed.clear();
            }
            for text in typed {
                // A space starts no search: it selects.
                if state.typed.is_empty() && text.trim().is_empty() {
                    continue;
                }
                state.typed.push_str(&text);
                state.typed_at = now;
                let typed = state.typed.to_lowercase();
                // A first letter looks past the focused row; more letters refine from it.
                let from = if state.typed.chars().count() == 1 {
                    index + 1
                } else {
                    index
                };
                found = (0..keys.len())
                    .map(|offset| (from + offset) % keys.len())
                    .find(|&at| {
                        rows.get(at)
                            .is_some_and(|row| row.title.to_lowercase().starts_with(&typed))
                    });
            }
            let choose = state.typed.is_empty()
                && list.input_mut(|input| {
                    crate::common::press::take(input, Modifiers::NONE, Key::Enter)
                        || crate::common::press::take(input, Modifiers::NONE, Key::Space)
                });
            if !state.typed.is_empty() {
                // The space belongs to the title being typed: the focused row takes no press.
                list.input_mut(|input| input.consume_key(Modifiers::NONE, Key::Space));
            }
            if choose && let Some(key) = keys.get(index) {
                out.selected = Some((*key).to_owned());
            }
            if let Some(key) = target.or(found).and_then(|target| keys.get(target)) {
                state.focus = Some((*key).to_owned());
                state.keyboard = true;
                // egui's own arrow navigation would move focus again.
                list.memory_mut(|memory| memory.move_focus(egui::FocusDirection::None));
            }
            if rows.get(index).is_some_and(|&row| self.has_menu(row))
                && list.input_mut(|input| {
                    input.consume_key(Modifiers::SHIFT, Key::F10)
                        || input.consume_key(Modifiers::NONE, Key::Menu)
                })
            {
                keyed_menu = Some(index);
            }
        }

        // The rows scroll under the header.
        let heading = self
            .heading
            .clone()
            .filter(|heading| !heading.trim().is_empty());
        let name = self
            .label
            .clone()
            .or_else(|| heading.clone())
            .unwrap_or_else(|| strings::CONVERSATIONS.to_owned());
        let body_top = list.cursor().min.y;
        let body = Rect::from_min_max(pos2(rect.min.x, body_top), rect.max);
        let mut body_ui = list.new_child(
            UiBuilder::new()
                .max_rect(body)
                .layout(egui::Layout::top_down(egui::Align::Min)),
        );
        let tab_stop = state
            .active
            .clone()
            .filter(|key| keys.contains(&key.as_str()))
            .or_else(|| selected.clone().filter(|key| keys.contains(&key.as_str())))
            .or_else(|| keys.first().map(|key| (*key).to_owned()));
        let show_load = self.load_more && !loading;
        let mut load_focused = false;
        let mut row_rects: Vec<Rect> = Vec::new();
        let viewport = egui::ScrollArea::vertical()
            .id_salt(id.with("body"))
            .auto_shrink([false, false])
            .max_height(body.height())
            .show_revealing(&mut body_ui, |ui| {
                ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
                let inner_width = ui.available_width();
                if let Some(heading) = &heading {
                    // `.ui-chat-list__heading { padding: 4px 10px 6px; font-size: md }`.
                    let galley = ui.painter().layout(
                        heading.clone(),
                        theme.font(tokens.font_size_md, Weight::Regular),
                        theme.muted(),
                        inner_width - 2.0 * PAD_X,
                    );
                    let (at, heading_response) = ui.allocate_exact_size(
                        vec2(inner_width, galley.size().y + 10.0),
                        Sense::hover(),
                    );
                    crate::common::access::info_labeled(
                        &heading_response,
                        Role::Label,
                        true,
                        heading,
                    );
                    ui.painter().galley(
                        pos2(at.min.x + PAD_X, at.min.y + 4.0),
                        galley,
                        theme.muted(),
                    );
                }
                let grid = ui.scope_builder(
                    UiBuilder::new()
                        .id_salt("grid")
                        .accessibility_role(Role::Grid)
                        .accessibility_label(name.clone()),
                    |ui| {
                        if loading {
                            skeleton_rows(ui, &theme, LOADING_ROWS, self.loading_rows);
                            status(ui, id.with("status"), strings::LOADING_CONVERSATIONS);
                            return;
                        }
                        if rows.is_empty() {
                            let text = if query.trim().is_empty() {
                                self.empty_state
                                    .clone()
                                    .unwrap_or_else(|| strings::NO_CONVERSATIONS.to_owned())
                            } else {
                                strings::NO_MATCHING_CONVERSATIONS.to_owned()
                            };
                            // `.ui-chat-list__empty { padding: 16px 10px }`.
                            egui::Frame::new()
                                .inner_margin(egui::Margin::symmetric(PAD_X as i8, 16))
                                .show(ui, |ui| {
                                    EmptyState::new("")
                                        .description(text)
                                        .size(Size::Sm)
                                        .show(ui, |_| {});
                                });
                        }
                        let count = rows.len();
                        for (index, conversation) in rows.iter().enumerate() {
                            let key = conversation.id.as_str();
                            let height = row_height(&theme, conversation);
                            let (rect, _) =
                                ui.allocate_exact_size(vec2(inner_width, height), Sense::hover());
                            let tab = tab_stop.as_deref() == Some(key);
                            let sense = if tab { Sense::click() } else { Sense::CLICK };
                            let response = ui.interact(rect, row_id(key), sense);
                            row_rects.push(rect);
                            if state.focus.as_deref() == Some(key) {
                                response.request_focus();
                                response.scroll_to_me(None);
                                state.focus = None;
                            }
                            let is_selected = selected.as_deref() == Some(key);
                            if response.clicked() {
                                out.selected = Some(key.to_owned());
                                response.request_focus();
                                state.keyboard = false;
                            }
                            if response.secondary_clicked() || response.long_touched() {
                                // A pointer opening the menu first focuses the row.
                                response.request_focus();
                                state.keyboard = false;
                            }
                            if response.has_focus() {
                                state.active = Some(key.to_owned());
                                if focus_visible(&response) {
                                    state.keyboard = true;
                                }
                            }
                            let time = time_text(
                                conversation,
                                self.now,
                                &self.clock,
                                self.fallback_after_days,
                            );
                            let label = row_label(conversation, time.as_deref());
                            crate::common::access::info_labeled(&response, Role::Row, true, &label);
                            let description = conversation.last_message.clone();
                            ui.ctx().accesskit_node_builder(response.id, |node| {
                                node.set_selected(is_selected);
                                if let Some(message) = description {
                                    node.set_description(message);
                                }
                            });
                            let background = ui.painter().add(Shape::Noop);
                            paint_row(
                                ui,
                                rect,
                                &RowPaint {
                                    conversation,
                                    query: marks.as_ref(),
                                    time: time.as_deref(),
                                },
                            );
                            // The menu, by pointer or by keys (RC-CHAT-LIST-12).
                            let mut menu_open = false;
                            if self.has_menu(conversation)
                                && let Some(menu) = self.context_menu.as_mut()
                            {
                                let title = conversation.title.as_str();
                                let by_pointer =
                                    crate::menu::pointer_context_menu(&response, |m| {
                                        name_menu(m, title);
                                        menu(m, conversation);
                                    });
                                let by_keys = crate::menu::keyed_context_menu(
                                    &response,
                                    keyed_menu == Some(index),
                                    |m| {
                                        name_menu(m, title);
                                        menu(m, conversation);
                                    },
                                );
                                menu_open = by_pointer.is_some() || by_keys.is_some();
                            }
                            // `[data-hovered], [data-pressed], [data-menu-open]`: the hover fill;
                            // selected: between hover and pressed.
                            let fill = if is_selected {
                                Some(Theme::mix(theme.hover(), theme.pressed(), 0.5))
                            } else if response.hovered()
                                || response.is_pointer_button_down_on()
                                || menu_open
                            {
                                Some(theme.hover())
                            } else {
                                None
                            };
                            let corner = rusty_theme::radius(tokens.radius_lg);
                            if let Some(fill) = fill {
                                ui.painter()
                                    .set(background, Shape::rect_filled(rect, corner, fill));
                            }
                            if response.has_focus() && state.keyboard {
                                paint_focus_inset(ui.painter(), rect, corner, &theme);
                            }
                            // Edge fades: a veil of the canvas over the last two rows.
                            if self.edge_fades && show_load && index + 2 >= count {
                                let amount = if index + 1 == count { 0.38 } else { 0.2 };
                                ui.painter().rect_filled(rect, corner, veil(&theme, amount));
                            }
                            if index + 1 < count {
                                ui.add_space(ROW_GAP);
                            }
                        }
                        if loading_more {
                            skeleton_rows(ui, &theme, LOADING_MORE_ROWS, self.loading_rows);
                            status(ui, id.with("status"), strings::LOADING_MORE_CONVERSATIONS);
                        }
                    },
                );
                let _ = grid;
                if show_load {
                    let (at, _) =
                        ui.allocate_exact_size(vec2(inner_width, MIN_HEIGHT), Sense::hover());
                    let load_id = id.with("load-more");
                    let text = if loading_more {
                        strings::LOADING
                    } else {
                        strings::LOAD_MORE
                    };
                    let pressed = row_button(
                        ui,
                        at,
                        load_id,
                        None,
                        text,
                        theme.font(tokens.font_size, Weight::Regular),
                        theme.muted(),
                        loading_more,
                    );
                    if pressed && !loading_more {
                        out.load_more = true;
                        state.load_anchor = keys.last().map(|key| (*key).to_owned());
                    }
                    load_focused = ui.memory(|memory| memory.has_focus(load_id));
                }
            });
        // Rows that fit the view, for Page Up and Page Down.
        let view = viewport.inner_rect.height();
        let average = if row_rects.is_empty() {
            MIN_HEIGHT
        } else {
            row_rects.iter().map(Rect::height).sum::<f32>() / row_rects.len() as f32
        };
        state.page = ((view / (average + ROW_GAP)).floor() as usize).max(1);

        // The Load more row left while it held focus: focus the row listed last when it was
        // pressed, else the last row.
        if state.load_focused && !show_load {
            let anchor = state
                .load_anchor
                .take()
                .filter(|key| keys.contains(&key.as_str()))
                .or_else(|| keys.last().map(|key| (*key).to_owned()));
            if let Some(key) = anchor {
                state.active = Some(key.clone());
                state.focus = Some(key);
                state.keyboard = true;
                ui.ctx().request_repaint();
            }
        }
        state.load_focused = load_focused;

        if let Some(key) = &out.selected
            && !self.controlled
        {
            state.selected = Some(key.clone());
        }
        if state.focus.is_some() {
            ui.ctx().request_repaint();
        }
        ui.data_mut(|data| data.insert_temp(id, state));
        out
    }
}

/// A ghost row-wide button: its glyph, if any, then `text`, start-aligned, as New chat and Load more draw;
/// pending, a spinner at its end. Returns whether it was pressed.
#[expect(
    clippy::too_many_arguments,
    reason = "the two rows differ in each of these"
)]
fn row_button(
    ui: &Ui,
    rect: Rect,
    id: Id,
    glyph: Option<Glyph>,
    text: &str,
    font: egui::FontId,
    color: egui::Color32,
    pending: bool,
) -> bool {
    let theme = Theme::of(ui);
    let tokens = theme.tokens;
    let response = ui.interact(rect, id, Sense::click());
    let name = if pending {
        strings::LOADING_MORE_CONVERSATIONS
    } else {
        text
    };
    crate::common::access::info_labeled(&response, Role::Button, true, name);
    let corner = rusty_theme::radius(tokens.radius_lg);
    if response.is_pointer_button_down_on() {
        ui.painter().rect_filled(rect, corner, theme.pressed());
    } else if response.hovered() {
        ui.painter().rect_filled(rect, corner, theme.hover());
    }
    if response.has_focus() && focus_visible(&response) {
        paint_focus_inset(ui.painter(), rect, corner, &theme);
    }
    let icon = tokens.icon_size_md;
    let glyph_rect = Rect::from_min_size(
        pos2(rect.min.x + BUTTON_PAD, rect.center().y - icon / 2.0),
        vec2(icon, icon),
    );
    let text_left = match glyph {
        Some(glyph) => {
            glyph.paint(ui.painter(), glyph_rect, color);
            // `gap: 10px` after the glyph.
            glyph_rect.max.x + 10.0
        }
        None => rect.min.x + BUTTON_PAD,
    };
    let galley = ui.painter().layout_no_wrap(text.to_owned(), font, color);
    ui.painter().galley(
        pos2(text_left, rect.center().y - galley.size().y / 2.0),
        galley,
        color,
    );
    if pending {
        // `.ui-chat-list__load-more .ui-button__spinner { inset: 0 10px 0 auto }`.
        let spinner = Rect::from_min_size(
            pos2(rect.max.x - PAD_X - icon, rect.center().y - icon / 2.0),
            vec2(icon, icon),
        );
        Spinner::new()
            .size(icon)
            .color(theme.muted())
            .paint(ui, spinner);
    }
    response.clicked() && !pending
}

/// `count` placeholder rows shaped like `shape` rows, hidden from assistive technology
/// (RC-CHAT-LIST-8).
fn skeleton_rows(ui: &mut Ui, theme: &Theme, count: usize, shape: ChatListLoadingRows) {
    let width = ui.available_width();
    // Titles of different lengths, so the placeholders read as a list.
    let lengths = [0.72, 0.54, 0.84, 0.62];
    for row in 0..count {
        let height = if shape == ChatListLoadingRows::Avatars {
            36.0
        } else {
            MIN_HEIGHT
        };
        let (rect, _) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
        let mut left = rect.min.x + PAD_X;
        let start = match shape {
            ChatListLoadingRows::Titles => None,
            ChatListLoadingRows::Icons => Some((18.0, SkeletonShape::Rectangle)),
            ChatListLoadingRows::Avatars => Some((32.0, SkeletonShape::Circle)),
        };
        if let Some((side, form)) = start {
            let at =
                Rect::from_min_size(pos2(left, rect.center().y - side / 2.0), vec2(side, side));
            ui.put(at, Skeleton::new().shape(form).size(vec2(side, side)));
            left += side + 10.0;
        }
        let text_width = rect.max.x - PAD_X - left;
        let line = 0.8 * theme.tokens.font_size;
        if shape == ChatListLoadingRows::Avatars {
            let title = Rect::from_min_size(
                pos2(left, rect.center().y - line - 1.0),
                vec2(text_width * 0.46, line),
            );
            ui.put(
                title,
                Skeleton::new()
                    .shape(SkeletonShape::Text)
                    .size(title.size()),
            );
            let preview = Rect::from_min_size(
                pos2(left, rect.center().y + 3.0),
                vec2(text_width * 0.88, line * 0.8),
            );
            ui.put(
                preview,
                Skeleton::new()
                    .shape(SkeletonShape::Text)
                    .size(preview.size()),
            );
        } else {
            let length = lengths.get(row % lengths.len()).copied().unwrap_or(1.0);
            let title = Rect::from_min_size(
                pos2(left, rect.center().y - line / 2.0),
                vec2(text_width * length, line),
            );
            ui.put(
                title,
                Skeleton::new()
                    .shape(SkeletonShape::Text)
                    .size(title.size()),
            );
        }
    }
}

/// Names a conversation's menu by its title.
fn name_menu(menu: &mut Menu<'_>, title: &str) {
    let ui = menu.ui();
    let id = ui.unique_id();
    let label = strings::conversation_menu(title);
    ui.ctx()
        .accesskit_node_builder(id, |node| node.set_label(label));
}

/// A status that assistive technology reads, drawn nowhere.
fn status(ui: &Ui, id: Id, text: &str) {
    let response = ui.interact(
        Rect::from_min_size(ui.cursor().min, vec2(1.0, 1.0)),
        id,
        Sense::hover(),
    );
    let text = text.to_owned();
    ui.ctx().accesskit_node_builder(response.id, |node| {
        node.set_role(Role::Status);
        node.set_live(egui::accesskit::Live::Polite);
        node.set_label(text);
    });
}
