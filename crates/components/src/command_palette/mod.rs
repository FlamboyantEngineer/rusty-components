//! Command palette: a modal dialog holding a search field over a menu of commands that narrows
//! as the reader types, opened from anywhere by a chord (`specs/COMMAND-PALETTE.md`, after
//! ui-components' `CommandPalette`).

mod entries;

use std::{borrow::Cow, collections::BTreeMap, sync::Arc};

use egui::{
    Color32, Context, FontId, Frame, Id, Key, KeyboardShortcut, Margin, Modifiers, Order, Rect,
    Sense, Stroke, TextEdit, Ui, UiBuilder, accesskit::Role, pos2, vec2,
};
use rusty_theme::{Size, Theme, Weight};

pub use entries::{Command, CommandEntry, CommandFilter, rank_commands};
use entries::{PaletteRow, Ranked, RowKind, commands_in, find_command, resolve_page, rows_of};

use crate::common::access::accesskit_node;
use crate::{
    Button, CloseReason, Glyph, Menu, MenuItem, Spinner, TextMatchQuery, Variant,
    overlay::{Focus, blocking_layer, fade, stack_touch, take_escape},
    strings,
    text_match::match_job,
};

/// A page of more commands than this draws only the rows in view (RC-COMMAND-PALETTE-2.9).
const WINDOWED_COMMANDS: usize = 100;

/// What a palette keeps between frames while open.
#[derive(Clone, Debug, Default)]
struct PaletteState {
    query: String,
    /// The ids of the branch commands opened, outermost first.
    path: Vec<String>,
    /// The text typed on each page before the open one.
    saved: Vec<String>,
    /// The highlighted command's id.
    highlight: Option<String>,
    /// The query the highlight was chosen for.
    highlight_for: Option<String>,
    /// Passes left in which to move focus to the search field.
    focus_search: u8,
    /// The search field held focus at the end of the last pass.
    search_focused: bool,
    /// The highlight moved by a key: scroll it into view.
    keyed: bool,
    /// The commands the typed text keeps, ranked.
    ranked: Option<Arc<Ranked>>,
    /// How tall each kind of row draws.
    heights: BTreeMap<RowKind, f32>,
    /// The command whose row has the focus, by its place.
    focused_row: Option<usize>,
}

/// What [`CommandPalette::show`] reports.
#[derive(Debug, Default)]
pub struct CommandPaletteResponse {
    /// The command run this frame (`onAction`).
    pub action: Option<String>,
    /// The palette opened this frame, by its chord or the caller.
    pub opened: bool,
    /// The palette closed this frame, and why.
    pub closed: Option<CloseReason>,
    /// The text typed on the open page, for a caller that loads results for it.
    pub query: String,
}

/// A modal palette of commands found by typing (RC-COMMAND-PALETTE-1).
#[must_use = "show it with `.show(ctx, &mut open)`"]
pub struct CommandPalette<'a> {
    id: Id,
    entries: &'a [CommandEntry],
    label: String,
    placeholder: String,
    size: Size,
    shortcut: Option<KeyboardShortcut>,
    filter: Filter<'a>,
    empty: String,
    loading: bool,
}

/// How typed text narrows the commands.
enum Filter<'a> {
    Rank,
    Custom(CommandFilter<'a>),
    None,
}

impl std::fmt::Debug for CommandPalette<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CommandPalette")
            .field("id", &self.id)
            .field("label", &self.label)
            .field("size", &self.size)
            .field("shortcut", &self.shortcut)
            .finish_non_exhaustive()
    }
}

impl<'a> CommandPalette<'a> {
    /// A palette of `entries`, opened by Ctrl+K (Command+K on macOS).
    pub fn new(
        id_salt: impl std::hash::Hash + std::fmt::Debug,
        entries: &'a [CommandEntry],
    ) -> Self {
        Self {
            id: Id::unique(("rusty-command-palette", id_salt)),
            entries,
            label: strings::COMMAND_PALETTE.to_owned(),
            placeholder: strings::SEARCH_COMMANDS.to_owned(),
            size: Size::Md,
            shortcut: Some(KeyboardShortcut::new(Modifiers::COMMAND, Key::K)),
            filter: Filter::Rank,
            empty: strings::NO_RESULTS.to_owned(),
            loading: false,
        }
    }

    /// Names the dialog (`aria-label`); "Command palette" by default.
    pub fn label(mut self, label: impl Into<String>) -> Self {
        self.label = label.into();
        self
    }

    /// Names and hints the search field; "Search commands" by default.
    pub fn placeholder(mut self, placeholder: impl Into<String>) -> Self {
        self.placeholder = placeholder.into();
        self
    }

    /// `Sm`, `Md` (the default) or `Lg`: the panel's width, the field's height and the rows'
    /// density.
    pub fn size(mut self, size: Size) -> Self {
        self.size = size;
        self
    }

    /// The chord that opens and closes it; `None` registers none.
    pub fn shortcut(mut self, shortcut: Option<KeyboardShortcut>) -> Self {
        self.shortcut = shortcut;
        self
    }

    /// Replaces the ranking with a test of a command's label or keyword against the typed text.
    pub fn filter(mut self, filter: CommandFilter<'a>) -> Self {
        self.filter = Filter::Custom(filter);
        self
    }

    /// Keeps every command whatever the typed text, for results the caller filtered itself.
    pub fn no_filter(mut self) -> Self {
        self.filter = Filter::None;
        self
    }

    /// Shown while no command matches; "No results" by default.
    pub fn empty_text(mut self, text: impl Into<String>) -> Self {
        self.empty = text.into();
        self
    }

    /// Ends the list with a loading row (`loadingState`).
    pub fn loading(mut self, loading: bool) -> Self {
        self.loading = loading;
        self
    }

    /// Shows the palette while `open` is true, and opens it on its chord; running a command,
    /// Escape on an empty field, a press outside or the chord close it (RC-COMMAND-PALETTE-1.1).
    pub fn show(self, ctx: &Context, open: &mut bool) -> CommandPaletteResponse {
        let id = self.id;
        let state_id = id.with("state");
        let focus = Focus::new(id);
        let mut response = CommandPaletteResponse::default();
        if !*open {
            focus.close(ctx);
            ctx.data_mut(|data| data.remove::<PaletteState>(state_id));
            // RC-COMMAND-PALETTE-1.3: the chord opens it, unless another modal overlay is up.
            let other_modal = ctx.memory(egui::Memory::top_modal_layer).is_some();
            if let Some(shortcut) = self.shortcut
                && !other_modal
                && ctx.input_mut(|input| input.consume_shortcut(&shortcut))
            {
                *open = true;
                response.opened = true;
                ctx.request_repaint();
            }
            return response;
        }
        if focus.open(ctx) {
            response.opened = true;
            ctx.data_mut(|data| {
                data.insert_temp(
                    state_id,
                    PaletteState {
                        focus_search: 3,
                        ..PaletteState::default()
                    },
                );
            });
        }
        stack_touch(ctx, id);
        let mut state: PaletteState = ctx.data(|data| data.get_temp(state_id)).unwrap_or_default();
        let theme = Theme::of_ctx(ctx);
        let opacity = fade(ctx, id);
        let scrim = theme.tokens.scrim.color().gamma_multiply(opacity);
        let mut run: Option<String> = None;
        let mut close: Option<CloseReason> = None;
        let mut back = false;
        let search_id = id.with("search");

        // Keys read against last pass's focus: egui drops focus on Escape before the pass runs.
        let in_search = state.search_focused;
        crate::common::typing::settle_typing(ctx, search_id);
        if let Some(shortcut) = self.shortcut
            && ctx.input_mut(|input| input.consume_shortcut(&shortcut))
        {
            close = Some(CloseReason::Trigger);
        }
        let (page, titles) = resolve_page(self.entries, &state.path);
        let windowed = commands_in(page).len() > WINDOWED_COMMANDS;
        let ranked = matches!(self.filter, Filter::Rank)
            .then(|| Ranked::of(&mut state.ranked, page, &state.query));
        // A blank query keeps the page as it is: borrowed, not copied.
        let shown: Cow<'_, [CommandEntry]> = match &self.filter {
            _ if state.query.trim().is_empty() => Cow::Borrowed(page),
            Filter::Rank => ranked
                .as_ref()
                .map_or(Cow::Borrowed(page), |ranked| Cow::Borrowed(&ranked.shown)),
            Filter::Custom(filter) => Cow::Owned(rank_commands(page, &state.query, Some(*filter))),
            Filter::None => Cow::Borrowed(page),
        };
        let commands = commands_in(&shown);
        let enabled: Vec<&str> = commands
            .iter()
            .filter(|command| command.enabled)
            .map(|command| command.id.as_str())
            .collect();
        // RC-COMMAND-PALETTE-2.3: typing highlights the first matching command.
        if state.highlight_for.as_deref() != Some(state.query.as_str())
            || state
                .highlight
                .as_deref()
                .is_none_or(|highlight| !enabled.contains(&highlight))
        {
            state.highlight = enabled.first().map(|id| (*id).to_owned());
            state.highlight_for = Some(state.query.clone());
            // The list may stand scrolled past it.
            state.keyed = true;
        }
        if in_search {
            let step = ctx.input_mut(|input| {
                if input.consume_key(Modifiers::NONE, Key::ArrowDown) {
                    Some(true)
                } else if input.consume_key(Modifiers::NONE, Key::ArrowUp) {
                    Some(false)
                } else {
                    None
                }
            });
            if let Some(down) = step
                && !enabled.is_empty()
            {
                let at = state
                    .highlight
                    .as_deref()
                    .and_then(|highlight| enabled.iter().position(|id| *id == highlight));
                // Wraps at either end.
                let count = enabled.len();
                let next = match (at, down) {
                    (Some(at), true) => (at + 1) % count,
                    (Some(at), false) => (at + count - 1) % count,
                    (None, true) => 0,
                    (None, false) => count - 1,
                };
                state.highlight = enabled.get(next).map(|id| (*id).to_owned());
                state.keyed = true;
            }
            if ctx.input_mut(|input| crate::common::press::take(input, Modifiers::NONE, Key::Enter))
            {
                run.clone_from(&state.highlight);
            }
            if state.query.is_empty()
                && !state.path.is_empty()
                && ctx.input_mut(|input| input.consume_key(Modifiers::NONE, Key::Backspace))
            {
                back = true;
            }
        }
        if close.is_none() && take_escape(ctx, id) {
            // RC-COMMAND-PALETTE-2.3, 2.8: Escape clears the text, then leaves an inner page,
            // then closes.
            if !state.query.is_empty() {
                state.query.clear();
                state.focus_search = 2;
            } else if !state.path.is_empty() {
                back = true;
            } else {
                close = Some(CloseReason::Escape);
            }
        }

        let layer_id = id.with("layer");
        let label = self.label.clone();
        let rows = rows_of(&shown);
        let query = TextMatchQuery::new(&state.query);
        let mut lit_row: Option<Id> = None;
        let (_, outside) = blocking_layer(
            ctx,
            layer_id,
            Order::Foreground,
            scrim,
            true,
            |ui, screen| {
                ui.set_opacity(opacity);
                let (panel_width, field_height, field_size) = match self.size {
                    Size::Xs | Size::Sm => (480.0_f32, 38.0, theme.tokens.font_size_md),
                    Size::Md => (560.0, 44.0, theme.tokens.font_size_lg),
                    Size::Lg => (640.0, 50.0, theme.tokens.font_size_lg),
                };
                // `.ui-command-palette { padding: 12vh 16px 16px }`, the panel
                // `width: min(560px, 100%); max-height: min(480px, 76vh)`.
                let width = panel_width.min(screen.width() - 32.0).max(0.0);
                let max_height = 480.0_f32.min(screen.height() * 0.76);
                let top = screen.top() + screen.height() * 0.12;
                let panel = Rect::from_min_size(
                    pos2(screen.center().x - width / 2.0, top),
                    vec2(width, max_height),
                );
                let last: Option<Rect> = ui.data(|data| data.get_temp(id.with("panel")));
                ui.interact(
                    last.unwrap_or(panel),
                    id.with("dialog"),
                    Sense::CLICK | Sense::DRAG,
                );
                focus.draws_in(ui);
                crate::overlay::describe(ui, Role::Dialog, &label);
                let mut child = ui.new_child(
                    UiBuilder::new()
                        .id_salt(id.with("panel-ui"))
                        .max_rect(panel)
                        .layout(egui::Layout::top_down(egui::Align::Min)),
                );
                let frame = crate::overlay::panel_frame(&theme, Margin::ZERO);
                let drawn = frame
                    .show(&mut child, |ui| {
                        ui.set_width((width - 2.0).max(0.0));
                        ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
                        if let Some(title) = titles.last() {
                            back |= page_row(ui, &theme, title);
                        }
                        search_row(
                            ui,
                            &theme,
                            &mut state,
                            search_id,
                            &self.placeholder,
                            field_height,
                            field_size,
                        );
                        let rest = (max_height - ui.min_rect().height() - 2.0).max(0.0);
                        egui::ScrollArea::vertical()
                            .id_salt(id.with("list"))
                            .max_height(rest)
                            .auto_shrink([false, true])
                            .show(ui, |ui| {
                                // `.ui-menu { padding: 4px }`.
                                Frame::new().inner_margin(Margin::same(4)).show(ui, |ui| {
                                    ui.set_width(ui.available_width());
                                    if commands.is_empty() && !self.loading {
                                        empty_row(ui, &theme, &self.empty);
                                    }
                                    Menu::rows(ui, self.size, |menu| {
                                        let view = RowsView {
                                            theme: &theme,
                                            id,
                                            rows: &rows,
                                            query: &query,
                                            windowed,
                                        };
                                        let drawn = view.show(menu, &mut state);
                                        lit_row = drawn.lit;
                                        if drawn.pressed.is_some() {
                                            run = drawn.pressed;
                                        }
                                    });
                                    if self.loading {
                                        loading_row(ui, &theme);
                                    }
                                });
                            });
                    })
                    .response
                    .rect;
                ui.data_mut(|data| data.insert_temp(id.with("panel"), drawn));
            },
        );
        // RC-COMMAND-PALETTE-3.1: the field points at the highlighted command.
        let placeholder = self.placeholder.clone();
        accesskit_node(ctx, search_id, &mut |node| {
            node.set_role(Role::SearchInput);
            node.set_label(placeholder.as_str());
            if let Some(row) = lit_row {
                node.set_active_descendant(row.accesskit_id());
            }
        });
        state.keyed = false;
        if outside && close.is_none() {
            close = Some(CloseReason::Outside);
        }

        // RC-COMMAND-PALETTE-2.1, 2.8: a command runs, or opens its page.
        if let Some(chosen) = run
            && let Some(command) = find_command(&shown, &chosen)
            && command.enabled
        {
            if command.commands.is_some() {
                state.saved.push(std::mem::take(&mut state.query));
                state.path.push(command.id.clone());
                state.highlight_for = None;
                state.focus_search = 2;
            } else {
                response.action = Some(command.id.clone());
                if !command.keep_open {
                    close = close.or(Some(CloseReason::Content));
                }
            }
        }
        if back {
            state.path.pop();
            state.query = state.saved.pop().unwrap_or_default();
            state.highlight_for = None;
            state.focus_search = 2;
        }
        response.query.clone_from(&state.query);
        if let Some(reason) = close {
            *open = false;
            response.closed = Some(reason);
            focus.close(ctx);
            ctx.data_mut(|data| data.remove::<PaletteState>(state_id));
            ctx.request_repaint();
        } else {
            ctx.data_mut(|data| data.insert_temp(state_id, state));
        }
        response
    }
}

/// `.ui-command-palette__page`: Back and the page's title above the search field. Returns
/// whether Back was pressed.
fn page_row(ui: &mut Ui, theme: &Theme, title: &str) -> bool {
    // `padding: 6px 8px 0; gap: 4px`.
    Frame::new()
        .inner_margin(Margin {
            left: 8,
            right: 8,
            top: 6,
            bottom: 0,
        })
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                let back = ui
                    .add(
                        Button::icon(Glyph::ChevronLeft, strings::BACK)
                            .variant(Variant::Ghost)
                            .size(Size::Sm),
                    )
                    .clicked();
                crate::common::text_cut(
                    ui,
                    title,
                    theme.font(theme.tokens.font_size_sm, Weight::Strong),
                    theme.muted(),
                );
                back
            })
            .inner
        })
        .inner
}

/// `.ui-command-palette__search`: the search glyph and a borderless field over a bottom border.
fn search_row(
    ui: &mut Ui,
    theme: &Theme,
    state: &mut PaletteState,
    search_id: Id,
    placeholder: &str,
    height: f32,
    font_size: f32,
) {
    let row_width = ui.available_width();
    let row = ui.horizontal(|ui| {
        // `padding: 0 12px; gap: 8px`.
        ui.add_space(12.0);
        let (glyph_rect, _) = ui.allocate_exact_size(vec2(18.0, height), Sense::hover());
        Glyph::MagnifyingGlass.paint(
            ui.painter(),
            Rect::from_center_size(glyph_rect.center(), vec2(18.0, 18.0)),
            theme.muted(),
        );
        ui.add_space(8.0);
        let font = theme.font(font_size, Weight::Regular);
        let line = crate::common::edit_line(ui, &font);
        let margin = ((height - line) / 2.0).max(0.0);
        let hint = crate::common::placeholder(ui, placeholder, &font, theme.muted());
        crate::common::typing::before_edit(ui, search_id, &state.query);
        let edit = TextEdit::singleline(&mut state.query)
            .id(search_id)
            .interactive(ui.is_enabled())
            .frame(Frame::NONE)
            .font(font)
            .text_color(theme.text())
            .hint_text(hint)
            .return_key(None)
            .margin(Margin::symmetric(0, margin as i8))
            .desired_width((row_width - 12.0 - 18.0 - 8.0 - 12.0).max(0.0))
            .show(ui);
        let response = edit.response;
        if state.focus_search > 0 {
            response.request_focus();
            state.focus_search -= 1;
            ui.ctx().request_repaint();
        }
        if response.changed() {
            state.highlight_for = None;
        }
        state.search_focused = response.has_focus();
    });
    let rect = row.response.rect;
    ui.painter().hline(
        ui.max_rect().x_range(),
        rect.bottom() - 0.5,
        Stroke::new(1.0, theme.border()),
    );
}

/// The palette's rows: sections, separators and commands, the typed text marked in each label.
struct RowsView<'v> {
    theme: &'v Theme,
    id: Id,
    rows: &'v [PaletteRow<'v>],
    query: &'v TextMatchQuery,
    /// Only the rows in view draw.
    windowed: bool,
}

/// What the rows reported.
#[derive(Default)]
struct RowsDrawn {
    /// The command pressed.
    pressed: Option<String>,
    /// The highlighted row.
    lit: Option<Id>,
}

/// `.ui-menu { gap: 1px }`.
const ROW_GAP: f32 = 1.0;

impl RowsView<'_> {
    fn show(&self, menu: &mut Menu<'_>, state: &mut PaletteState) -> RowsDrawn {
        let mut drawn = RowsDrawn::default();
        let highlight = state.highlight.clone();
        let focused = state.focused_row.take();
        let row_height = Size::Md.control_height(self.theme.tokens);
        // A row on either side of the view, so that Tab goes on past its edge.
        let view = menu.ui().clip_rect().y_range().expand(row_height);
        // The room of the rows left out since the last one drawn.
        let mut skipped = 0.0;
        for (place, row) in self.rows.iter().enumerate() {
            let kind = row.kind();
            let known = state.heights.get(&kind).copied();
            let height = known.unwrap_or(row_height);
            let top = menu.ui().cursor().min.y + skipped;
            let lit = matches!(row, PaletteRow::Command(command) if highlight.as_ref() == Some(&command.id));
            // The first row of a kind draws wherever it is, to learn how tall the others are.
            if self.windowed
                && known.is_some()
                && !lit
                && focused != Some(place)
                && !view.intersects(egui::Rangef::new(top, top + height))
            {
                skipped += height + ROW_GAP;
                continue;
            }
            skip(menu, &mut skipped);
            let before = menu.ui().cursor().min.y;
            match row {
                PaletteRow::Separator => menu.separator(),
                PaletteRow::Title(title) => menu.section(*title),
                PaletteRow::Command(command) => {
                    self.command(menu, place, command, lit, state, &mut drawn);
                }
            }
            let measured = menu.ui().cursor().min.y - before - ROW_GAP;
            if self.windowed && known.is_none_or(|known| (known - measured).abs() > 0.5) {
                state.heights.insert(kind, measured);
                let ctx = menu.ui().ctx();
                crate::common::lay_out_again(ctx, known.is_none(), "a palette row's height");
            }
        }
        skip(menu, &mut skipped);
        drawn
    }

    fn command(
        &self,
        menu: &mut Menu<'_>,
        place: usize,
        command: &Command,
        lit: bool,
        state: &mut PaletteState,
        drawn: &mut RowsDrawn,
    ) {
        let label = match_job(
            self.theme,
            &command.label,
            Some(self.query),
            FontId::default(),
            Color32::PLACEHOLDER,
        );
        let mut item = MenuItem::new(label)
            .tone(command.tone)
            .enabled(command.enabled)
            .highlighted(lit);
        if let Some(glyph) = command.glyph {
            item = item.glyph(glyph);
        }
        if let Some(description) = &command.description {
            item = item.description(description.clone());
        }
        if let Some(shortcut) = &command.shortcut {
            item = item.shortcut(shortcut.clone());
        }
        // By its place among all rows, not among those drawn, so that scrolling keeps its focus.
        let row_id = self.id.with(("command", place, &command.id));
        let scope = UiBuilder::new().scope_id(row_id);
        let response = menu.ui().scope_builder(scope, |ui| ui.add(item)).inner;
        if response.has_focus() {
            state.focused_row = Some(place);
        }
        if lit {
            drawn.lit = Some(response.id);
            accesskit_node(menu.ui().ctx(), response.id, &mut |node| {
                node.set_selected(true);
            });
            if state.keyed {
                response.scroll_to_me(None);
            }
        }
        if command.enabled
            && response.hovered()
            && menu.ui().input(|input| input.pointer.is_moving())
        {
            state.highlight = Some(command.id.clone());
        }
        if response.clicked() {
            drawn.pressed = Some(command.id.clone());
        }
    }
}

/// Takes the room of the rows left out.
fn skip(menu: &mut Menu<'_>, skipped: &mut f32) {
    if *skipped > 0.0 {
        menu.ui().allocate_space(vec2(0.0, *skipped - ROW_GAP));
        *skipped = 0.0;
    }
}

/// `.ui-command-palette__empty`: muted, centred, `padding: 16px 8px`.
fn empty_row(ui: &mut Ui, theme: &Theme, text: &str) {
    Frame::new()
        .inner_margin(Margin::symmetric(8, 16))
        .show(ui, |ui| {
            ui.vertical_centered(|ui| {
                ui.label(egui::RichText::new(text).color(theme.muted()));
            });
        });
}

/// The menu's loading row: a spinner and "Loading".
fn loading_row(ui: &mut Ui, theme: &Theme) {
    Frame::new()
        .inner_margin(Margin::symmetric(8, 6))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                ui.add(Spinner::new().size(14.0));
                ui.label(egui::RichText::new(strings::LOADING).color(theme.muted()));
            });
        });
}
