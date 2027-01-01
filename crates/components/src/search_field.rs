//! Search field: a query box with a search glyph, a busy indicator and a clear button
//! (`specs/SEARCH-FIELD.md`, after ui-components' `SearchField`).

use std::fmt;

use egui::{Id, IdSalt, Key, Modifiers, Rect, Response, Sense, Shape, Ui, accesskit, pos2, vec2};
use rusty_theme::{Size, Theme, Weight};

use crate::common::access::accesskit_node;
use crate::common::memory;
use crate::common::text_edit::BareText;
use crate::common::{access::Describe as _, setters};
use crate::{
    Button, Glyph, Spinner, Variant,
    common::keys::{CommitKeys, CommitRule, commit_keys},
    field::{
        Density, Field, FieldReport, FrameState, Issue, LabelLayout, Validation, ValidationStatus,
        frame_shapes,
    },
    field_value::TextCheck,
    strings,
};

/// Where a search field's label goes (`labelLayout`, RC-SEARCH-FIELD-2.1).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum SearchLabelLayout {
    /// The box alone, the label naming its input: the default.
    #[default]
    ControlOnly,
    /// The label above the box, the description and message below it.
    LabelControl,
}

/// A search or filter box, as ui-components' `SearchField` (RC-SEARCH-FIELD-1): the query is
/// not a stored value, so it has no dirty state or commit; Enter submits it, Escape and the clear
/// button empty it.
///
/// ```no_run
/// # egui::__run_test_ui(|ui| {
/// # let mut query = String::new();
/// use rusty_components::SearchField;
/// let search = SearchField::new("Search files", &mut query).show(ui);
/// if let Some(query) = search.submitted {
///     // Run the search.
/// }
/// # });
/// ```
#[must_use = "show it with `.show(ui)`"]
pub struct SearchField<'a> {
    label: String,
    value: &'a mut String,
    placeholder: Option<String>,
    layout: SearchLabelLayout,
    description: Option<String>,
    help: crate::FieldHelp,
    size: Size,
    width: Option<f32>,
    pending: bool,
    read_only: bool,
    /// It searches what the widget around it shows, so a locked form leaves it usable.
    of_view: bool,
    /// Which presses of Enter submit: by default the first, whatever the modifiers.
    enter_rule: CommitRule,
    enabled: bool,
    clear_label: Option<String>,
    clear_text: Option<String>,
    validate: Option<TextCheck<'a>>,
    id_salt: Option<IdSalt>,
}

/// What [`SearchField::show`] reports.
pub struct SearchFieldResponse {
    /// The input's response.
    pub response: Response,
    /// The query changed this frame (`onChange`): typed, cleared or emptied by Escape.
    pub changed: bool,
    /// Enter submitted the query this frame (`onSubmit`).
    pub submitted: Option<String>,
    /// The clear button or Escape emptied the query this frame (`onClear`).
    pub cleared: bool,
    /// What `validate` made of the query.
    pub validation: Validation,
}

impl fmt::Debug for SearchFieldResponse {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SearchFieldResponse")
            .field("changed", &self.changed)
            .field("submitted", &self.submitted)
            .field("cleared", &self.cleared)
            .field("validation", &self.validation)
            .finish_non_exhaustive()
    }
}

impl<'a> SearchField<'a> {
    /// A search box named `label` editing `query`.
    pub fn new(label: impl Into<String>, query: &'a mut String) -> Self {
        Self {
            label: label.into(),
            value: query,
            placeholder: None,
            layout: SearchLabelLayout::default(),
            description: None,
            help: crate::FieldHelp::default(),
            size: Size::Md,
            width: None,
            pending: false,
            read_only: false,
            of_view: false,
            enter_rule: CommitRule {
                first_enter: true,
                ..CommitRule::default()
            },
            enabled: true,
            clear_label: None,
            clear_text: None,
            validate: None,
            id_salt: None,
        }
    }

    setters! {
        /// A hint shown while the box is empty.
        placeholder(placeholder: impl Into<String>) = Some(placeholder.into());
        /// Where the label goes.
        label_layout(layout: SearchLabelLayout) => layout = layout;
        /// Help under the box, in the label-control layout.
        description(description: impl Into<String>) = Some(description.into());
        /// Help for the control, inline under it unless [`Self::help_button`] puts it in a help
        /// button's tooltip (RC-FIELD-1.7).
        help(help: impl Into<String>) => help.text = Some(help.into());
        /// Shows the help from a help button after the control; off by default (RC-FIELD-1.7).
        help_button(show: bool) => help.button = show;
        /// The box's size: `md` for toolbars and panels, `sm` and `xs` for dense chrome
        /// (RC-SEARCH-FIELD-1.2).
        size(size: Size) = size;
        /// The width; 240 pixels by default (`.ui-search-field { width: 240px }`).
        width(width: f32) = crate::layout::bound(width);
        /// Shows a busy indicator after the query while results load (RC-SEARCH-FIELD-2.3).
        pending(pending: bool) = pending;
        /// Shows the query without letting it change.
        read_only(read_only: bool) = read_only;
        /// Disables the box.
        enabled(enabled: bool) = enabled;
        /// Names the clear button; "Clear search" by default.
        clear_label(label: impl Into<String>) = Some(label.into());
        /// Draws the clear button as this text instead of a cross.
        clear_text(text: impl Into<String>) = Some(text.into());
        /// Checks the query; an error marks it invalid, a warning only advises
        /// (RC-SEARCH-FIELD-2.2).
        validate(validate: impl Fn(&str) -> Vec<Issue> + 'a) = Some(Box::new(validate));
        /// Names the box's kept state; the label by default.
        id_salt(id_salt: impl std::hash::Hash + fmt::Debug) = Some(IdSalt::new(id_salt));
    }

    /// Marks the search of a widget's own list, which changes only what is shown: it stays usable
    /// in a locked form (RC-FORM-1.13).
    pub(crate) fn of_view(mut self) -> Self {
        self.of_view = true;
        self
    }

    /// Reads Enter as a find box does: each key repeat submits, and Enter with Alt, Control or
    /// Command is left to the surface around (RC-FIND-BAR-1.3).
    pub(crate) fn find_keys(mut self) -> Self {
        self.enter_rule = CommitRule {
            free_enter: true,
            ..CommitRule::default()
        };
        self
    }

    /// Draws the search box.
    pub fn show(self, ui: &mut Ui) -> SearchFieldResponse {
        crate::common::upright(ui, |ui| self.show_upright(ui))
    }

    /// [`Self::show`] in a layout that runs down from the top left.
    fn show_upright(mut self, ui: &mut Ui) -> SearchFieldResponse {
        self.read_only |= !self.of_view && crate::form::read_only(ui);
        let salt = self
            .id_salt
            .unwrap_or_else(|| crate::common::memory::own_salt(ui, ("search-field", &self.label)));
        let enabled = self.enabled && ui.is_enabled();
        // `.ui-search-field { width: 240px; max-width: 100% }`.
        let width = self.width.unwrap_or(240.0).min(ui.available_width());
        crate::common::wrap_for(ui, width);
        let content = |ui: &mut Ui| match self.layout {
            SearchLabelLayout::ControlOnly => {
                let id = ui.make_persistent_id(salt);
                let (response, _) = self.control(ui, id, width, enabled);
                response
            }
            SearchLabelLayout::LabelControl => {
                let mut field = Field::new(self.label.clone())
                    .label_layout(LabelLayout::LabelControl)
                    .size(self.size)
                    .density(Density::Compact)
                    .width(width);
                if let Some(description) = &self.description {
                    field = field.description(description.clone());
                }
                field = field.with_help(&self.help);
                field
                    .show(ui, salt, |ui, context| {
                        self.control(ui, context.id, width, enabled)
                    })
                    .inner
            }
        };
        crate::common::enabled_ui(ui, enabled, |ui| {
            if !enabled {
                crate::common::undim(ui);
            }
            content(ui)
        })
        .inner
    }

    fn control(
        self,
        ui: &mut Ui,
        id: Id,
        width: f32,
        enabled: bool,
    ) -> (SearchFieldResponse, FieldReport) {
        let theme = Theme::of(ui);
        let tokens = theme.tokens;
        let control_id = id.with("control");
        let editable = enabled && !self.read_only;
        let composing_id = id.with("composing");
        // Focus as it was last frame: egui drops it on Escape before the field runs.
        let (mut composing, had_focus): (bool, bool) =
            memory::load(ui.ctx(), composing_id).unwrap_or((false, false));
        let CommitKeys { enter, escape } =
            commit_keys(ui, had_focus, &mut composing, self.enter_rule);
        let mut changed = false;
        let mut cleared = false;
        // Escape empties a query and stops there; an empty box lets it go on
        // (RC-SEARCH-FIELD-1.4).
        if escape && editable && !self.value.is_empty() {
            self.value.clear();
            changed = true;
            cleared = true;
            ui.input_mut(|input| input.consume_key(Modifiers::NONE, Key::Escape));
            ui.memory_mut(|memory| memory.request_focus(control_id));
        }

        let height = self.size.control_height(tokens);
        let small = matches!(self.size, Size::Xs | Size::Sm);
        let top_left = ui.cursor().min;
        let rect = Rect::from_min_size(top_left, vec2(width, height));
        let background = ui.painter().add(Shape::Noop);
        let hit = ui.interact(rect, id.with("frame"), Sense::CLICK);
        // `.ui-search-field__group { padding: 0 4px 0 8px; gap: 6px }`.
        let gap = 6.0;
        let glyph_side = if small { 14.0 } else { 16.0 };
        let glyph_rect = Rect::from_center_size(
            pos2(rect.min.x + 8.0 + glyph_side / 2.0, rect.center().y),
            vec2(glyph_side, glyph_side),
        );
        Glyph::MagnifyingGlass.paint(ui.painter(), glyph_rect, theme.muted());

        let show_clear = editable && !self.value.is_empty();
        // The clear button fits inside the frame: `calc(var(--ref-control-height) - 6px)`.
        let button_side = height - 6.0;
        let clear_name = self
            .clear_label
            .clone()
            .unwrap_or_else(|| strings::CLEAR_SEARCH.to_owned());
        let clear_width = match (&self.clear_text, show_clear) {
            (_, false) => 0.0,
            (None, true) => button_side,
            (Some(text), true) => {
                let font = theme.control_font(Size::Xs, Weight::Medium);
                crate::common::galley(ui, text.as_str(), font).size().x + 16.0
            }
        };
        let spinner_side = Size::Md.icon_size(tokens);
        let end_width = if self.pending {
            spinner_side + gap
        } else {
            0.0
        } + if show_clear { clear_width + gap } else { 0.0 };
        let text_left = glyph_rect.max.x + gap;
        let text_right = rect.max.x - 4.0 - end_width;
        let font = theme.control_font(self.size, Weight::Regular);
        let line = crate::common::edit_line(ui, &font);
        let text_rect = Rect::from_min_size(
            pos2(text_left, rect.center().y - line / 2.0),
            vec2((text_right - text_left).max(0.0), line),
        );
        let mut child = ui.new_child(crate::common::column_in(text_rect));
        let color = if enabled { theme.text() } else { theme.muted() };
        let look = BareText {
            color: Some(color),
            placeholder: self.placeholder.as_deref(),
            enabled,
            locked: self.read_only,
            frame: Some(rect),
            ..BareText::new(control_id, &font, text_rect.width())
        };
        let mut response = look.show(&mut child, self.value).response.response;
        changed |= response.changed();
        // After the text edit has run, so it does not take the press as one outside it.
        if hit.clicked() && enabled {
            ui.memory_mut(|memory| memory.request_focus(control_id));
        }

        let mut x = text_rect.max.x + gap;
        if self.pending {
            let spinner_rect = Rect::from_center_size(
                pos2(x + spinner_side / 2.0, rect.center().y),
                vec2(spinner_side, spinner_side),
            );
            Spinner::new()
                .size(spinner_side)
                .color(theme.muted())
                .paint(ui, spinner_rect);
            let spinner = ui.interact(spinner_rect, id.with("spinner"), Sense::hover());
            spinner.describe(&|| {
                egui::WidgetInfo::labeled(egui::Role::ProgressIndicator, true, strings::LOADING)
            });
            x += spinner_side + gap;
        }
        if show_clear {
            let clear_rect = Rect::from_min_size(
                pos2(x, rect.center().y - button_side / 2.0),
                vec2(clear_width, button_side),
            );
            let button = match &self.clear_text {
                Some(text) => Button::new(text.as_str()).size(Size::Xs),
                None => Button::icon(Glyph::XMark, clear_name.as_str()).size(Size::Xs),
            }
            .variant(Variant::Ghost)
            .height(button_side);
            let clear = ui
                .push_id(id.with("clear"), |ui| ui.put(clear_rect, button))
                .inner;
            if clear.clicked() {
                self.value.clear();
                changed = true;
                cleared = true;
                ui.memory_mut(|memory| memory.request_focus(control_id));
            }
        }
        ui.allocate_rect(rect, Sense::hover());

        let submitted = (enter && had_focus && editable && !cleared).then(|| self.value.clone());
        let issues = self
            .validate
            .as_ref()
            .map(|validate| validate(self.value))
            .unwrap_or_default();
        let validation = Validation::decide(false, self.value.is_empty(), issues, false);
        // `.ui-search-field__group[data-focus-within]`: focus anywhere in the box.
        let focus_within = response.has_focus() || ui.memory(|memory| memory.has_focus(control_id));
        let corner = if small {
            rusty_theme::radius(tokens.radius_full)
        } else {
            rusty_theme::radius(tokens.radius)
        };
        let state = FrameState {
            focused: focus_within,
            status: match validation.status {
                ValidationStatus::Warning => ValidationStatus::Valid,
                status @ (ValidationStatus::Valid
                | ValidationStatus::Invalid
                | ValidationStatus::Pending) => status,
            },
            read_only: self.read_only,
            disabled: !enabled,
            dirty: false,
        };
        ui.painter().set(
            background,
            Shape::Vec(frame_shapes(rect, corner, &theme, state)),
        );
        let focused_now = focus_within || cleared;
        memory::store(ui.ctx(), composing_id, (composing, focused_now));
        if changed {
            response.mark_changed();
        }
        accesskit_node(ui.ctx(), control_id, &mut |node| {
            node.set_role(accesskit::Role::SearchInput);
        });
        if self.layout == SearchLabelLayout::ControlOnly {
            crate::text_field::describe_text(
                ui.ctx(),
                control_id,
                Some(&self.label),
                validation.is_invalid(),
                self.read_only,
            );
        }
        let report = FieldReport::of(control_id, validation.clone(), self.read_only, None);
        (
            SearchFieldResponse {
                response,
                changed,
                submitted,
                cleared,
                validation,
            },
            report,
        )
    }
}
