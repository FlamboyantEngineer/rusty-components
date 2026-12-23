//! The insert menus (RC-RICH-TEXT-EDITOR-8): the slash menu that opens as `/` is typed
//! ([`InsertMenu`]) and the toolbar's insert button ([`InsertMenuButton`]), listing the blocks
//! [`insert_items`] gives, as ui-components' `insert-menu.tsx` and `insert-items.ts`.

use egui::{Event, Id, Key, Modifiers, Rect, Ui, accesskit, vec2};
use rusty_theme::Size;

use super::engine::BlockId;
use super::{RichTextCommand, RichTextController, block_items, wrap_items};
use crate::button::Button;
use crate::completion_list::{Completion, CompletionList, completion_option_id, score_completion};
use crate::glyph::Glyph;
use crate::menu::{DropdownMenu, MenuItem};

/// `divider`: the horizontal rule between blocks.
const DIVIDER: &str = "Divider";
/// `insert`: labels the insert button.
const INSERT: &str = "Insert";
/// `insertCommands`: names the slash menu's list.
const INSERT_COMMANDS: &str = "Insert commands";

/// An entry of the insert menus: a command with a label, matched by its label and keywords
/// (ui-components' `InsertMenuItem`).
#[derive(Clone, Debug, PartialEq)]
#[must_use]
pub struct InsertMenuItem {
    /// Identifies the entry, such as `heading-1`.
    pub id: String,
    /// What the entry says.
    pub label: String,
    /// A short explanation shown beside the label.
    pub description: Option<String>,
    /// A glyph before the label in the insert button's menu.
    pub glyph: Option<Glyph>,
    /// Other words that find it, such as `title` for a heading.
    pub keywords: Vec<String>,
    /// What choosing it runs at the caret.
    pub command: RichTextCommand,
}

impl InsertMenuItem {
    /// An entry `id` labelled `label` that runs `command`.
    pub fn new(id: impl Into<String>, label: impl Into<String>, command: RichTextCommand) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            description: None,
            glyph: None,
            keywords: Vec::new(),
            command,
        }
    }

    /// A short explanation shown beside the label.
    pub fn description(mut self, description: impl Into<String>) -> Self {
        self.description = Some(description.into());
        self
    }

    /// A glyph before the label in the insert button's menu.
    pub fn glyph(mut self, glyph: Glyph) -> Self {
        self.glyph = Some(glyph);
        self
    }

    /// Other words that find the entry.
    pub fn keywords<S: Into<String>>(mut self, keywords: impl IntoIterator<Item = S>) -> Self {
        self.keywords = keywords.into_iter().map(Into::into).collect();
        self
    }

    /// Its best score against `query`: the label's or a keyword's, stopping at a prefix match.
    fn score(&self, query: &str) -> Option<usize> {
        let mut best = score_completion(&self.label, query);
        if best == Some(0) {
            return best;
        }
        for keyword in &self.keywords {
            match score_completion(keyword, query) {
                Some(0) => return Some(0),
                Some(score) if best.is_none_or(|best| score < best) => best = Some(score),
                _ => {}
            }
        }
        best
    }
}

/// The words beside a built-in entry's label that find it.
fn default_keywords(id: &str) -> &'static [&'static str] {
    match id {
        "paragraph" => &["plain", "text"],
        "heading-1" => &["title", "h1"],
        "heading-2" => &["subtitle", "h2"],
        "heading-3" => &["h3"],
        "code-block" => &["pre", "snippet"],
        "bullet-list" => &["unordered", "ul"],
        "numbered-list" => &["ordered", "ol"],
        "task-list" => &["todo", "checkbox"],
        "quote" => &["blockquote", "citation"],
        "divider" => &["rule", "hr", "line", "separator"],
        _ => &[],
    }
}

/// The built-in entries (text blocks, lists, quote and divider), then `extra`
/// (RC-RICH-TEXT-EDITOR-8.1).
pub fn insert_items(extra: impl IntoIterator<Item = InsertMenuItem>) -> Vec<InsertMenuItem> {
    let divider = InsertMenuItem::new(
        "divider",
        DIVIDER,
        RichTextCommand::insert("horizontalRule"),
    )
    .glyph(Glyph::Minus);
    block_items()
        .into_iter()
        .chain(wrap_items())
        .map(|item| InsertMenuItem::new(item.id, item.label, item.command).glyph(item.glyph))
        .chain([divider])
        .map(|item| {
            let keywords = default_keywords(&item.id);
            item.keywords(keywords.iter().copied())
        })
        .chain(extra)
        .collect()
}

/// The entries matching `query` by label or keyword, best match first and otherwise in their
/// order; an empty query keeps them all.
pub fn match_insert_items<'i>(items: &'i [InsertMenuItem], query: &str) -> Vec<&'i InsertMenuItem> {
    if query.is_empty() {
        return items.iter().collect();
    }
    let mut scored: Vec<(usize, &InsertMenuItem)> = items
        .iter()
        .filter_map(|item| item.score(query).map(|score| (score, item)))
        .collect();
    scored.sort_by_key(|(score, _)| *score);
    scored.into_iter().map(|(_, item)| item).collect()
}

/// The entries the schema supports, then `extra`.
fn supported(controller: &RichTextController<'_>, extra: &[InsertMenuItem]) -> Vec<InsertMenuItem> {
    let mut items = insert_items([]);
    items.retain(|item| controller.supports(&item.command));
    items.extend(extra.iter().cloned());
    items
}

/// What the slash menu keeps between frames.
#[derive(Clone, Debug, Default)]
struct SlashMemory {
    /// The menu showed last frame, so the document left the list keys to it this frame.
    open: bool,
    /// The active entry.
    active: usize,
    /// The query the active entry was picked for.
    query: String,
    /// Escape closed the menu for the slash at this block and offset.
    dismissed: Option<(BlockId, u32)>,
}

/// The keys the open menu took this frame.
#[derive(Default)]
struct MenuKeys {
    step: isize,
    choose: bool,
    dismiss: bool,
}

/// Reads and takes the open menu's keys; keys an input method owns are left alone.
#[expect(
    clippy::wildcard_enum_match_arm,
    reason = "egui's keys: only the named ones act here, and egui adds more"
)]
fn menu_keys(ui: &Ui) -> MenuKeys {
    let mut keys = MenuKeys::default();
    ui.input_mut(|input| {
        let composing = input
            .events
            .iter()
            .any(|event| matches!(event, Event::Ime(_)));
        if composing {
            return;
        }
        for event in &input.events {
            if let Event::Key {
                key,
                pressed: true,
                modifiers,
                ..
            } = event
                && modifiers.is_none()
            {
                match key {
                    Key::ArrowDown => keys.step += 1,
                    Key::ArrowUp => keys.step -= 1,
                    Key::Enter | Key::Tab => keys.choose = true,
                    Key::Escape => keys.dismiss = true,
                    _ => {}
                }
            }
        }
        for key in [
            Key::ArrowDown,
            Key::ArrowUp,
            Key::Enter,
            Key::Tab,
            Key::Escape,
        ] {
            while input.consume_key(Modifiers::NONE, key) {}
        }
    });
    keys
}

/// The slash menu (RC-RICH-TEXT-EDITOR-8.1, 8.2): typed `/` at the start of a text block or
/// after white space opens a completion list of the blocks to insert at the slash, filtered by
/// what follows it. Arrow keys move the active entry, Enter or Tab insert it in place of the
/// slash and query as one edit, Escape closes the menu for that slash. Focus stays in the
/// document. Draw it in the editor's [`chrome`](super::RichTextEditor::chrome).
///
/// ```no_run
/// # egui::__run_test_ui(|ui| {
/// use rusty_components::{InsertMenu, RichTextDocument, RichTextEditor};
/// let mut notes = RichTextDocument::empty();
/// RichTextEditor::new("Notes", &mut notes)
///     .chrome(|ui, editor| InsertMenu::new().show(ui, editor))
///     .show(ui);
/// # });
/// ```
#[derive(Clone, Debug, Default)]
#[must_use = "show it with `.show(ui, controller)`"]
pub struct InsertMenu {
    items: Vec<InsertMenuItem>,
    label: Option<String>,
}

impl InsertMenu {
    /// The slash menu of the built-in entries.
    pub fn new() -> Self {
        Self::default()
    }

    /// Entries after the built-in ones (`items`).
    pub fn items(mut self, items: impl IntoIterator<Item = InsertMenuItem>) -> Self {
        self.items = items.into_iter().collect();
        self
    }

    /// Names the list; "Insert commands" by default.
    pub fn label(mut self, label: impl Into<String>) -> Self {
        self.label = Some(label.into());
        self
    }

    /// Shows the menu while a slash query stands at the caret.
    pub fn show(self, ui: &mut Ui, controller: &mut RichTextController<'_>) {
        let content = controller.content();
        let memory_id = content.with("insert-menu");
        let mut memory: SlashMemory = ui.data(|data| data.get_temp(memory_id)).unwrap_or_default();
        if controller.is_editable() {
            ui.ctx().accesskit_node_builder(content, |node| {
                node.set_auto_complete(accesskit::AutoComplete::List);
                node.set_has_popup(accesskit::HasPopup::Listbox);
            });
        }
        let was_open = std::mem::take(&mut memory.open);
        let keys = if was_open {
            menu_keys(ui)
        } else {
            MenuKeys::default()
        };
        let shown = controller.slash().and_then(|(slash, rect)| {
            let at = (slash.block, slash.from);
            if memory.dismissed.is_some_and(|dismissed| dismissed != at) {
                memory.dismissed = None;
            }
            if keys.dismiss {
                memory.dismissed = Some(at);
            }
            (memory.dismissed.is_none()).then_some((slash.query, rect))
        });
        if shown.is_none() && controller.slash().is_none() {
            memory.dismissed = None;
        }
        if let Some((query, rect)) = shown {
            let items = supported(controller, &self.items);
            let matched: Vec<&InsertMenuItem> = match_insert_items(&items, &query)
                .into_iter()
                .filter(|item| controller.can_slash(&item.command))
                .collect();
            if !matched.is_empty() {
                if memory.query != query {
                    memory.query = query;
                    memory.active = 0;
                }
                let count = matched.len().cast_signed();
                memory.active =
                    (memory.active.cast_signed() + keys.step).rem_euclid(count) as usize;
                let label = self.label.as_deref().unwrap_or(INSERT_COMMANDS);
                let chosen = show_list(
                    ui,
                    controller,
                    content,
                    &matched,
                    &mut memory,
                    label,
                    rect,
                    &keys,
                );
                if let Some(command) = chosen {
                    controller.run_slash(command);
                } else {
                    memory.open = true;
                    controller.take_menu_keys();
                }
            }
        }
        ui.data_mut(|data| data.insert_temp(memory_id, memory));
    }
}

/// Draws the open list; answers the command chosen.
#[expect(
    clippy::too_many_arguments,
    reason = "one frame of the slash menu's state"
)]
fn show_list(
    ui: &Ui,
    controller: &mut RichTextController<'_>,
    content: Id,
    matched: &[&InsertMenuItem],
    memory: &mut SlashMemory,
    label: &str,
    slash: Rect,
    keys: &MenuKeys,
) -> Option<RichTextCommand> {
    let completions: Vec<Completion> = matched
        .iter()
        .map(|item| {
            let completion = Completion::new(item.label.clone());
            match &item.description {
                Some(description) => completion.description(description.clone()),
                None => completion,
            }
        })
        .collect();
    let refs: Vec<&Completion> = completions.iter().collect();
    let list_id = content.with("insert-menu-list");
    // `.ui-insert-menu__caret { width: 0 }` at the slash.
    let anchor = Rect::from_min_size(slash.min, vec2(1.0, slash.height()));
    let anchor = crate::common::layer::on_screen(ui.ctx(), ui.layer_id(), anchor);
    let shown = CompletionList::new(list_id, anchor, &refs)
        .active(Some(memory.active))
        .label(label)
        .scroll_to_active(keys.step != 0)
        .show(ui.ctx());
    let active = memory.active;
    ui.ctx().accesskit_node_builder(content, |node| {
        node.set_active_descendant(completion_option_id(list_id, active).accesskit_id());
        node.push_controlled(list_id.accesskit_id());
    });
    let shown = shown?;
    if let Some(index) = shown.hovered {
        memory.active = index;
    }
    if shown.pressed_inside {
        controller.focus();
    }
    let index = shown.action.or(keys.choose.then_some(memory.active))?;
    matched.get(index).map(|item| item.command.clone())
}

/// The insert button (RC-RICH-TEXT-EDITOR-8.3): an icon-only menu button labelled "Insert"
/// listing the same entries as the slash menu. Choosing one runs it at the selection and returns
/// focus to the document. It is disabled while the editor is not editable. Draw it in the
/// editor's [`toolbar`](super::RichTextEditor::toolbar).
#[derive(Clone, Debug, Default)]
#[must_use = "show it with `.show(ui, controller)`"]
pub struct InsertMenuButton {
    items: Vec<InsertMenuItem>,
    label: Option<String>,
}

impl InsertMenuButton {
    /// The button for the built-in entries.
    pub fn new() -> Self {
        Self::default()
    }

    /// Entries after the built-in ones.
    pub fn items(mut self, items: impl IntoIterator<Item = InsertMenuItem>) -> Self {
        self.items = items.into_iter().collect();
        self
    }

    /// Labels the button; "Insert" by default.
    pub fn label(mut self, label: impl Into<String>) -> Self {
        self.label = Some(label.into());
        self
    }

    /// Shows the button, and its menu while open.
    pub fn show(self, ui: &mut Ui, controller: &mut RichTextController<'_>) {
        let label = self.label.as_deref().unwrap_or(INSERT);
        let editable = controller.is_editable();
        let items = supported(controller, &self.items);
        // `.ui-insert-menu-button { margin-inline-start: 4px }`.
        ui.add_space(4.0);
        let trigger = Button::icon(Glyph::Plus, label)
            .size(Size::Sm)
            .tooltip(label)
            .enabled(editable);
        let (response, chosen) =
            DropdownMenu::from_button(trigger)
                .chevron(false)
                .show(ui, |menu| {
                    let mut chosen = None;
                    for item in &items {
                        let mut row = MenuItem::new(item.label.clone()).enabled(
                            controller.can(&item.command) || controller.is_active(&item.command),
                        );
                        if let Some(glyph) = item.glyph {
                            row = row.glyph(glyph);
                        }
                        if let Some(description) = &item.description {
                            row = row.description(description.clone());
                        }
                        if menu.add(row).clicked() {
                            chosen = Some(item.command.clone());
                        }
                    }
                    chosen
                });
        controller.track_focus(&response);
        controller.note_focus(chosen.is_some());
        let refocus_id = response.id.with("refocus");
        if let Some(command) = chosen.flatten() {
            if !controller.run(command) {
                controller.focus();
            }
            ui.data_mut(|data| data.insert_temp(refocus_id, true));
        } else if ui
            .data_mut(|data| data.remove_temp::<bool>(refocus_id))
            .is_some()
        {
            // The closing menu hands focus back to its button: take it to the document.
            controller.focus();
        }
    }
}
