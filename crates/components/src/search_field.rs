//! Search field: a query box with a search glyph, a busy indicator and a clear button
//! (`specs/SEARCH-FIELD.md`, after ui-components' `SearchField`).

use std::fmt;

use egui::{
    Align, Event, Id, IdSalt, ImeEvent, Key, Layout, Modifiers, Rect, Response, RichText, Sense,
    Shape, TextEdit, Ui, UiBuilder, Widget as _, accesskit, pos2, vec2,
};
use rusty_theme::{Size, Theme, Weight};

use crate::{
    Button, Glyph, Spinner, Variant,
    field::{
        Density, Field, FieldReport, FrameState, Issue, LabelLayout, Validation, ValidationStatus,
        frame_shapes,
    },
    input_group::{BareText, bare_edit},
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

type SearchValidator<'a> = Box<dyn Fn(&str) -> Vec<Issue> + 'a>;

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
    enabled: bool,
    clear_label: Option<String>,
    clear_text: Option<String>,
    validate: Option<SearchValidator<'a>>,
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
            enabled: true,
            clear_label: None,
            clear_text: None,
            validate: None,
            id_salt: None,
        }
    }

    /// A hint shown while the box is empty.
    pub fn placeholder(mut self, placeholder: impl Into<String>) -> Self {
        self.placeholder = Some(placeholder.into());
        self
    }

    /// Where the label goes.
    pub fn label_layout(mut self, layout: SearchLabelLayout) -> Self {
        self.layout = layout;
        self
    }

    /// Help under the box, in the label-control layout.
    pub fn description(mut self, description: impl Into<String>) -> Self {
        self.description = Some(description.into());
        self
    }

    /// Help for the control, inline under it unless [`Self::help_button`] puts it in a help
    /// button's tooltip (RC-FIELD-1.7).
    pub fn help(mut self, help: impl Into<String>) -> Self {
        self.help.text = Some(help.into());
        self
    }

    /// Shows the help from a help button after the control; off by default (RC-FIELD-1.7).
    pub fn help_button(mut self, show: bool) -> Self {
        self.help.button = show;
        self
    }

    /// The box's size: `md` for toolbars and panels, `sm` and `xs` for dense chrome
    /// (RC-SEARCH-FIELD-1.2).
    pub fn size(mut self, size: Size) -> Self {
        self.size = size;
        self
    }

    /// The width; 240 pixels by default (`.ui-search-field { width: 240px }`).
    pub fn width(mut self, width: f32) -> Self {
        self.width = Some(width);
        self
    }

    /// Shows a busy indicator after the query while results load (RC-SEARCH-FIELD-2.3).
    pub fn pending(mut self, pending: bool) -> Self {
        self.pending = pending;
        self
    }

    /// Shows the query without letting it change.
    pub fn read_only(mut self, read_only: bool) -> Self {
        self.read_only = read_only;
        self
    }

    /// Disables the box.
    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    /// Names the clear button; "Clear search" by default.
    pub fn clear_label(mut self, label: impl Into<String>) -> Self {
        self.clear_label = Some(label.into());
        self
    }

    /// Draws the clear button as this text instead of a cross.
    pub fn clear_text(mut self, text: impl Into<String>) -> Self {
        self.clear_text = Some(text.into());
        self
    }

    /// Checks the query; an error marks it invalid, a warning only advises
    /// (RC-SEARCH-FIELD-2.2).
    pub fn validate(mut self, validate: impl Fn(&str) -> Vec<Issue> + 'a) -> Self {
        self.validate = Some(Box::new(validate));
        self
    }

    /// Names the box's kept state; the label by default.
    pub fn id_salt(mut self, id_salt: impl std::hash::Hash + fmt::Debug) -> Self {
        self.id_salt = Some(IdSalt::new(id_salt));
        self
    }

    /// Draws the search box.
    pub fn show(self, ui: &mut Ui) -> SearchFieldResponse {
        let salt = self
            .id_salt
            .unwrap_or_else(|| IdSalt::new(("search-field", &self.label)));
        let enabled = self.enabled && ui.is_enabled();
        // `.ui-search-field { width: 240px; max-width: 100% }`.
        let width = self.width.unwrap_or(240.0).min(ui.available_width());
        ui.add_enabled_ui(enabled, |ui| match self.layout {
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
        let (mut composing, had_focus): (bool, bool) = ui
            .data(|data| data.get_temp(composing_id))
            .unwrap_or((false, false));
        let mut enter = false;
        let mut escape = false;
        if had_focus {
            ui.input(|input| {
                for event in &input.events {
                    match event {
                        Event::Ime(ImeEvent::Preedit { text, .. }) => composing = !text.is_empty(),
                        Event::Ime(ImeEvent::Commit(_)) => composing = false,
                        Event::Key {
                            key: Key::Enter,
                            pressed: true,
                            repeat: false,
                            ..
                        } if !composing => enter = true,
                        Event::Key {
                            key: Key::Escape,
                            pressed: true,
                            ..
                        } if !composing => escape = true,
                        _ => {}
                    }
                }
            });
        }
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
        let glyph_color = if enabled {
            theme.muted()
        } else {
            theme.disabled(theme.muted())
        };
        Glyph::MagnifyingGlass.paint(ui.painter(), glyph_rect, glyph_color);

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
        let line = ui.fonts_mut(|fonts| fonts.row_height(&font));
        let text_rect = Rect::from_min_size(
            pos2(text_left, rect.center().y - line / 2.0),
            vec2((text_right - text_left).max(0.0), line),
        );
        let mut child = ui.new_child(
            UiBuilder::new()
                .max_rect(text_rect)
                .layout(Layout::top_down(Align::Min)),
        );
        let color = if enabled { theme.text() } else { theme.muted() };
        let placeholder = self.placeholder.as_ref().map(|text| {
            RichText::new(text).font(font.clone()).color(if enabled {
                theme.muted()
            } else {
                theme.disabled(theme.muted())
            })
        });
        let look = BareText {
            id: control_id,
            font: &font,
            color,
            width: text_rect.width(),
            hint: placeholder.as_ref(),
            enabled,
        };
        let mut response = if self.read_only {
            bare_edit(TextEdit::singleline(&mut self.value.as_str()), &look)
                .return_key(None)
                .ui(&mut child)
        } else {
            bare_edit(TextEdit::singleline(self.value), &look)
                .return_key(None)
                .ui(&mut child)
        };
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
            spinner.widget_info(|| {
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
            .variant(Variant::Ghost);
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

        let submitted = (enter && had_focus && !cleared).then(|| self.value.clone());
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
                status => status,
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
        ui.data_mut(|data| data.insert_temp(composing_id, (composing, focused_now)));
        if changed {
            response.mark_changed();
        }
        let label = self.label.clone();
        let control_only = self.layout == SearchLabelLayout::ControlOnly;
        let invalid = validation.is_invalid();
        let read_only = self.read_only;
        ui.ctx().accesskit_node_builder(control_id, |node| {
            node.set_role(accesskit::Role::SearchInput);
            if control_only {
                node.set_label(label);
                if invalid {
                    node.set_invalid(accesskit::Invalid::True);
                }
                if read_only {
                    node.set_read_only();
                }
            }
        });
        let report = FieldReport {
            validation: validation.clone(),
            note: None,
            control_id: Some(control_id),
            read_only: self.read_only,
            actual: None,
            focus_id: None,
        };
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
