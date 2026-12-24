//! The editor's toolbars: `FormatToolbar` above the document and `SelectionToolbar` over
//! selected text (RC-RICH-TEXT-EDITOR-6, 7), as ui-components' `format-toolbar.tsx`,
//! `selection-toolbar.tsx` and `format-controls.tsx` draw them.

use egui::{Align, Id, Key, Layout, Ui, accesskit, vec2};
use rusty_theme::{Size, Theme};

use super::command::{FormatItem, block_items, history_items, mark_items, wrap_items};
use super::engine::Selection;
use super::{RichTextCommand, RichTextController};
use crate::button::{Button, ToggleButton, Variant};
use crate::common::access::accesskit_node;
use crate::common::memory;
use crate::common::part::str_part;
use crate::common::rove;
use crate::field::LabelLayout;
use crate::floating_toolbar::FloatingToolbar;
use crate::glyph::Glyph;
use crate::layout::toolbar_separator;
use crate::overlay::popover::Popover;
use crate::overlay::{InitialFocus, Placement, PlacementAlign};
use crate::picker::PickerOption;
use crate::select_field::SelectField;
use crate::strings;
use crate::text_field::TextField;

/// `textFormatting`: names the format toolbar.
const TEXT_FORMATTING: &str = "Text formatting";
/// `selectionFormatting`: names the selection toolbar.
const SELECTION_FORMATTING: &str = "Selection formatting";
/// `blockType`: names the block type select.
const BLOCK_TYPE: &str = "Block type";
/// `link`, `linkAddress`, `removeLink`, `apply`.
const LINK: &str = "Link";
const LINK_ADDRESS: &str = "Link address";
const REMOVE_LINK: &str = "Remove link";
const APPLY: &str = "Apply";
/// `.ui-format-toolbar__block-type { width: 150px }`.
const BLOCK_TYPE_WIDTH: f32 = 150.0;
/// The link editor's field: `.ui-format-toolbar__link-editor .ui-field { width: 240px }`.
const LINK_FIELD_WIDTH: f32 = 240.0;

/// Names a group of controls for assistive technology: a toolbar labelled `label`.
fn name_toolbar(ui: &Ui, label: &str) {
    let label = label.to_owned();
    accesskit_node(ui.ctx(), ui.unique_id(), &mut |node| {
        node.set_role(accesskit::Role::Toolbar);
        node.set_label(label.as_str());
    });
}

/// The formatting toolbar for the editor's [`toolbar`](super::RichTextEditor::toolbar) slot
/// (RC-RICH-TEXT-EDITOR-6.1): undo and redo, the block type, the marks, the link and the lists
/// and quote, each reflecting the selection. Commands the schema lacks are left out.
///
/// ```no_run
/// # egui::__run_test_ui(|ui| {
/// use rusty_components::{FormatToolbar, RichTextDocument, RichTextEditor};
/// let mut notes = RichTextDocument::empty();
/// RichTextEditor::new("Notes", &mut notes)
///     .toolbar(|ui, editor| FormatToolbar::new().show(ui, editor))
///     .show(ui);
/// # });
/// ```
#[derive(Debug, Default)]
#[must_use = "show it with `.show(ui, controller)`"]
pub struct FormatToolbar {
    label: Option<String>,
}

impl FormatToolbar {
    /// The toolbar, named "Text formatting".
    pub fn new() -> Self {
        Self::default()
    }

    /// Names the toolbar (`aria-label`).
    pub fn label(mut self, label: impl Into<String>) -> Self {
        self.label = Some(label.into());
        self
    }

    /// Draws the controls in a row and runs what the reader picks on `controller`.
    pub fn show(self, ui: &mut Ui, controller: &mut RichTextController<'_>) {
        self.show_with(ui, controller, |_, _| {});
    }

    /// Shows the toolbar with `extra` controls after its own, such as an
    /// [`InsertMenuButton`](super::InsertMenuButton) (ui-components' `children`).
    pub fn show_with(
        self,
        ui: &mut Ui,
        controller: &mut RichTextController<'_>,
        extra: impl FnOnce(&mut Ui, &mut RichTextController<'_>),
    ) {
        let label = self.label.unwrap_or_else(|| TEXT_FORMATTING.to_owned());
        // One row of small controls; its height bounds the separators.
        let height = Size::Sm.control_height(Theme::of(ui).tokens);
        let width = ui.available_width();
        // Top-aligned: a field placed in a centred row starts at the row's middle.
        ui.allocate_ui_with_layout(
            vec2(width, height),
            Layout::left_to_right(Align::Min),
            |ui| {
                name_toolbar(ui, &label);
                // `.ui-format-toolbar { gap: var(--ui-space-xs) }`: 4 px.
                ui.spacing_mut().item_spacing.x = 4.0;
                let id = controller.content().with("format-toolbar");
                let roves = rove::begin(ui, id, rove::Rove::default());
                format_buttons(ui, controller, &history_items(), false);
                toolbar_separator(ui);
                block_type_select(ui, controller);
                toolbar_separator(ui);
                format_buttons(ui, controller, &mark_items(), false);
                if controller.supports(&RichTextCommand::unset_link()) {
                    let salt = controller.content().with("format-toolbar-link");
                    link_button(ui, controller, salt);
                }
                toolbar_separator(ui);
                format_buttons(ui, controller, &wrap_items(), false);
                extra(ui, controller);
                roves.end(ui);
            },
        );
    }
}

/// Buttons for the commands the schema supports; marks, lists and the quote are toggle
/// buttons, pressed while their effect holds (RC-RICH-TEXT-EDITOR-6.1). With `focus_first`, the
/// first enabled button takes focus. Returns whether any ran.
fn format_buttons(
    ui: &mut Ui,
    controller: &mut RichTextController<'_>,
    items: &[FormatItem],
    mut focus_first: bool,
) -> bool {
    let mut ran = false;
    for item in items {
        if !controller.supports(&item.command) {
            continue;
        }
        let enabled = controller.can(&item.command);
        let tooltip = item.platform_tooltip(ui.ctx());
        let configure = |button: Button| {
            button
                .size(Size::Sm)
                .enabled(enabled)
                .tooltip(tooltip.clone())
        };
        let response = if item.command.is_toggle() {
            let mut on = controller.is_active(&item.command);
            ui.add(ToggleButton::icon(&mut on, item.glyph, item.label.clone()).button(configure))
        } else {
            ui.add(configure(Button::icon(item.glyph, item.label.clone())))
        };
        if focus_first && enabled {
            response.request_focus();
            focus_first = false;
        }
        controller.track_focus(&response);
        if response.clicked() {
            ran |= controller.run(item.command.clone());
        }
    }
    ran
}

/// The select of text block types (RC-RICH-TEXT-EDITOR-6.2): it shows the selection's block
/// type, and choosing one turns the selected blocks into it.
fn block_type_select(ui: &mut Ui, controller: &mut RichTextController<'_>) {
    let items: Vec<FormatItem> = block_items()
        .into_iter()
        .filter(|item| controller.supports(&item.command))
        .collect();
    let current = items
        .iter()
        .find(|item| controller.is_active(&item.command))
        .map(|item| item.id.to_owned());
    let mut value = current.clone();
    let shown = SelectField::single(BLOCK_TYPE, &mut value)
        .id_salt(controller.content().with("block-type"))
        .options(
            items
                .iter()
                .map(|item| PickerOption::new(item.id, item.label.clone()).icon(item.glyph)),
        )
        .placeholder(BLOCK_TYPE)
        .label_layout(LabelLayout::ControlOnly)
        .size(Size::Sm)
        .density(crate::Density::Compact)
        .width(BLOCK_TYPE_WIDTH)
        .committed(current.clone())
        .enabled(controller.is_editable())
        .show(ui);
    controller.track_focus(&shown.response);
    if shown.changed
        && value != current
        && let Some(item) = items.iter().find(|item| Some(item.id) == value.as_deref())
    {
        controller.run(item.command.clone());
    }
}

/// The address a typed link points at (ui-components' `toLinkAddress`): `www.example.org` and
/// `localhost:3000` read as `https://` addresses, `name@example.org` as a `mailto:` one; an
/// address with a scheme, or a relative one (starting with `/`, `#`, `?` or `.`), is kept as
/// typed.
pub(crate) fn link_address(typed: &str) -> String {
    let address = typed.trim();
    if address.is_empty() || address.starts_with(['/', '#', '?', '.']) {
        return address.to_owned();
    }
    let has_scheme = address
        .split_once(':')
        .is_some_and(|(scheme, _)| is_scheme(scheme));
    if has_scheme && !is_host_and_port(address) {
        return address.to_owned();
    }
    if is_email(address) {
        return format!("mailto:{address}");
    }
    format!("https://{address}")
}

/// `^[a-z][a-z\d+.-]*$`, case-insensitive.
fn is_scheme(scheme: &str) -> bool {
    let mut chars = scheme.chars();
    chars
        .next()
        .is_some_and(|first| first.is_ascii_alphabetic())
        && chars.all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '.' | '-'))
}

/// `^[a-z\d.-]+:\d+(?:[/?#]|$)`: a host and port, which reads like a scheme but is not one.
fn is_host_and_port(address: &str) -> bool {
    let Some((host, rest)) = address.split_once(':') else {
        return false;
    };
    let digits = rest
        .find(['/', '?', '#'])
        .map_or(rest, |end| str_part(rest, ..end));
    !host.is_empty()
        && host
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-'))
        && !digits.is_empty()
        && digits.chars().all(|c| c.is_ascii_digit())
}

/// `^[^@/\s]+@[^@/\s]+$`: one `@`, with no `/` before it.
fn is_email(address: &str) -> bool {
    let plain = |part: &str| {
        !part.is_empty() && !part.contains(['@', '/']) && !part.contains(char::is_whitespace)
    };
    address
        .split_once('@')
        .is_some_and(|(name, host)| plain(name) && plain(host))
}

/// The link button, pressed on a link, and its popover (RC-RICH-TEXT-EDITOR-6.3): an address
/// field that links the selection (or inserts the address at a caret), and a button that
/// removes the link.
fn link_button(ui: &mut Ui, controller: &mut RichTextController<'_>, salt: Id) {
    let link = controller.link();
    let sample = RichTextCommand::set_link("https://example.org");
    let enabled = controller.is_editable() && (link.is_some() || controller.can(&sample));
    let mut on = link.is_some();
    let trigger = ui.add(
        ToggleButton::icon(&mut on, Glyph::Link, LINK)
            .button(|button| button.size(Size::Sm).enabled(enabled).tooltip(LINK)),
    );
    controller.track_focus(&trigger);
    let address_id = trigger.id.with(salt).with("address");
    if trigger.clicked() {
        let address = link.clone().unwrap_or_default();
        memory::store(ui.ctx(), address_id, address);
    }
    let _ = Popover::new(salt.with("popover"))
        .label(LINK)
        .placement(Placement::BOTTOM.align(PlacementAlign::Start))
        .initial_focus(InitialFocus::First)
        .show(&trigger, |ui, close| {
            if !controller.is_editable() {
                close.close();
                return;
            }
            let mut address: String = memory::load(ui.ctx(), address_id).unwrap_or_default();
            let safe = |href: &str| {
                !href.is_empty()
                    && crate::safe_url::is_safe_url(href, &crate::safe_url::DEFAULT_URL_SCHEMES)
            };
            let shown = link_address(&address);
            let field = TextField::new(LINK_ADDRESS, &mut address)
                .id_salt(salt.with("field"))
                .width(LINK_FIELD_WIDTH)
                .error((!shown.is_empty() && !safe(&shown)).then_some(strings::URL_MISMATCH))
                .show(ui);
            // The field hands its text over as it changes or commits: read the address after it.
            let href = link_address(&address);
            let safe = safe(&href);
            controller.track_focus(&field.response);
            let entered = ui.input(|input| input.key_pressed(Key::Enter))
                && (field.response.has_focus() || field.response.lost_focus());
            let mut finished = false;
            ui.horizontal(|ui| {
                let apply = ui.add(
                    Button::new(APPLY)
                        .variant(Variant::Primary)
                        .size(Size::Sm)
                        .enabled(safe),
                );
                controller.track_focus(&apply);
                if (apply.clicked() || entered && safe)
                    && controller.run(RichTextCommand::set_link(href.clone()))
                {
                    finished = true;
                }
                if link.is_some() {
                    let remove = ui.add(
                        Button::new(REMOVE_LINK)
                            .start_glyph(Glyph::LinkSlash)
                            .size(Size::Sm),
                    );
                    controller.track_focus(&remove);
                    if remove.clicked() && controller.run(RichTextCommand::unset_link()) {
                        finished = true;
                    }
                }
            });
            memory::store(ui.ctx(), address_id, address);
            if finished {
                close.close();
            }
        });
}

/// A toolbar floating above selected text, for the editor's
/// [`chrome`](super::RichTextEditor::chrome) (RC-RICH-TEXT-EDITOR-7): the marks and the link
/// button. Alt+F10 moves focus into it from the document and Escape returns.
///
/// ```no_run
/// # egui::__run_test_ui(|ui| {
/// use rusty_components::{RichTextDocument, RichTextEditor, SelectionToolbar};
/// let mut notes = RichTextDocument::empty();
/// RichTextEditor::new("Notes", &mut notes)
///     .chrome(|ui, editor| SelectionToolbar::new().show(ui, editor))
///     .show(ui);
/// # });
/// ```
#[derive(Debug, Default)]
#[must_use = "show it with `.show(ui, controller)`"]
pub struct SelectionToolbar {
    label: Option<String>,
}

/// What the selection toolbar keeps between frames.
#[derive(Clone, Copy, Debug, Default)]
struct SelectionMemory {
    /// The selection the reader dismissed the toolbar for with Escape; it stays hidden for it.
    dismissed: Option<Selection>,
    /// A control of the toolbar had focus at the end of the last frame.
    focus_inside: bool,
}

impl SelectionToolbar {
    /// The toolbar, named "Selection formatting".
    pub fn new() -> Self {
        Self::default()
    }

    /// Names the toolbar (`aria-label`).
    pub fn label(mut self, label: impl Into<String>) -> Self {
        self.label = Some(label.into());
        self
    }

    /// Floats the toolbar over the selected text while the editor is editable and focused.
    pub fn show(self, ui: &mut Ui, controller: &mut RichTextController<'_>) {
        let label = self
            .label
            .unwrap_or_else(|| SELECTION_FORMATTING.to_owned());
        let id = controller.content().with("selection-toolbar");
        let mut memory: SelectionMemory = memory::load(ui.ctx(), id).unwrap_or_default();
        let target = controller.selection_rect();
        let selection = controller.selection();
        memory.dismissed = memory.dismissed.filter(|_| memory.dismissed == selection);
        let open = controller.is_editable()
            && target.is_some()
            && memory.dismissed.is_none()
            && (controller.document_focused() || memory.focus_inside);
        let focus_first = open && controller.take_toolbar_focus();
        let shown = FloatingToolbar::new(id, label.clone())
            .open(open)
            .target(target)
            .show(ui, |ui| {
                name_toolbar(ui, &label);
                ui.spacing_mut().item_spacing.x = 4.0;
                format_buttons(ui, controller, &mark_items(), focus_first);
                if controller.supports(&RichTextCommand::unset_link()) {
                    link_button(ui, controller, id.with("link"));
                }
            });
        if shown.close {
            memory.dismissed = selection;
            controller.focus();
        }
        memory.focus_inside = shown.has_focus;
        controller.note_focus(shown.has_focus);
        memory::store(ui.ctx(), id, memory);
    }
}

#[cfg(test)]
mod tests {
    use super::link_address;

    // RC-RICH-TEXT-EDITOR-6.3: how a typed address reads.
    #[test]
    fn typed_addresses_read_as_links() {
        let cases = [
            ("www.example.org", "https://www.example.org"),
            ("localhost:3000", "https://localhost:3000"),
            ("example.org:8080/x", "https://example.org:8080/x"),
            ("name@example.org", "mailto:name@example.org"),
            ("https://example.org", "https://example.org"),
            ("mailto:team@example.org", "mailto:team@example.org"),
            ("/guide", "/guide"),
            ("#start", "#start"),
            ("  ", ""),
        ];
        for (typed, address) in cases {
            assert_eq!(link_address(typed), address, "{typed}");
        }
    }
}
