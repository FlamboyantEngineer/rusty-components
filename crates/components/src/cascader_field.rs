//! Cascader field: one leaf of a hierarchy chosen through adjacent panels, its value the path of
//! option ids down to the leaf (`specs/CASCADER-FIELD.md`, after ui-components'
//! `CascaderField`).

use egui::{
    Event, Id, IdSalt, Key, Modifiers, Order, Rect, Response, Sense, Shape, Stroke, Ui, WidgetInfo,
    accesskit::Role, pos2, vec2,
};
use rusty_theme::{Size, Theme, Weight};

use crate::{
    Button, Field, FieldReport, Glyph, Issue, LabelLayout, Placement, PlacementAlign, Validation,
    ValidationMode,
    common::{focus_visible, galley},
    field::{FrameState, control_frame_shapes},
    overlay::Float,
    picker::popup_frame,
    strings,
};

/// One option of a cascader: a branch when it has children, or may load them, else a leaf
/// (RC-CASCADER-FIELD-1.2).
#[derive(Clone, Debug, PartialEq)]
#[must_use]
pub struct CascaderOption {
    /// The option's id, unique within its level.
    pub id: String,
    /// The option's label.
    pub label: String,
    /// Muted text under the label.
    pub description: Option<String>,
    /// A decorative icon before the label.
    pub icon: Option<Glyph>,
    /// Never chosen or opened, and skipped by the arrow keys.
    pub disabled: bool,
    /// The loaded children; `None` while they are not loaded.
    pub children: Option<Vec<CascaderOption>>,
    /// Has children to load: the field asks for them through `load_requested`.
    pub has_children: bool,
    /// Loading the children failed: the level shows the failure and Retry.
    pub load_failed: bool,
}

impl CascaderOption {
    /// A leaf named `label` with `id`.
    pub fn new(id: impl Into<String>, label: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            description: None,
            icon: None,
            disabled: false,
            children: None,
            has_children: false,
            load_failed: false,
        }
    }

    /// Muted text under the label.
    pub fn description(mut self, description: impl Into<String>) -> Self {
        self.description = Some(description.into());
        self
    }

    /// A decorative icon before the label.
    pub fn icon(mut self, icon: Glyph) -> Self {
        self.icon = Some(icon);
        self
    }

    /// Disables the option.
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// Makes the option a branch holding `children`.
    pub fn children(mut self, children: impl IntoIterator<Item = CascaderOption>) -> Self {
        self.children = Some(children.into_iter().collect());
        self
    }

    /// Makes the option a branch whose children load when it first opens.
    pub fn has_children(mut self, has_children: bool) -> Self {
        self.has_children = has_children;
        self
    }

    /// Marks the children's load as failed.
    pub fn load_failed(mut self, failed: bool) -> Self {
        self.load_failed = failed;
        self
    }

    /// Whether the option opens a level.
    pub fn is_branch(&self) -> bool {
        self.children.is_some() || self.has_children
    }
}

/// What a level of the open panels holds.
enum Level<'o> {
    Options(&'o [CascaderOption]),
    Loading,
    Failed,
}

/// The option of `level` with `id`.
fn find<'o>(level: &'o [CascaderOption], id: &str) -> Option<&'o CascaderOption> {
    level.iter().find(|option| option.id == id)
}

/// The options along `path` from the top level, as far as they are known.
fn walk<'o>(options: &'o [CascaderOption], path: &[String]) -> Vec<&'o CascaderOption> {
    let mut level = options;
    let mut found = Vec::new();
    for id in path {
        let Some(option) = find(level, id) else {
            break;
        };
        found.push(option);
        match &option.children {
            Some(children) => level = children,
            None => break,
        }
    }
    found
}

/// What a cascader field reports.
#[derive(Debug)]
pub struct CascaderFieldResponse {
    /// The trigger.
    pub response: Response,
    /// Whether the value changed this pass; a pick or a clear commits at once.
    pub changed: bool,
    /// Whether the panels opened (`Some(true)`) or closed this pass.
    pub open_changed: Option<bool>,
    /// Whether the panels are open after this pass.
    pub open: bool,
    /// Paths of branches whose children should load: the ids from the top level down to each
    /// branch (`loadChildren`). Each is asked once per opening, and again on Retry.
    pub load_requested: Vec<Vec<String>>,
    /// The field's validation, as its message line shows it.
    pub validation: Validation,
}

/// Where focus goes once the levels it needs are there.
#[derive(Clone, Debug, Default, PartialEq)]
struct Pending {
    /// The path to focus.
    path: Vec<String>,
    /// Then move on to the first enabled option of the last one's level.
    into: bool,
}

/// What a cascader field keeps between passes.
#[derive(Clone, Debug, Default)]
struct Memory {
    open: bool,
    /// The opened branches, one per level.
    active: Vec<String>,
    /// The focused option: its level and id.
    focus: Option<(usize, String)>,
    focus_now: bool,
    pending: Option<Pending>,
    /// The loads asked for in this opening.
    requested: Vec<Vec<String>>,
    /// Typeahead: the typed text and when it was last typed.
    typed: String,
    typed_at: f64,
    shown: bool,
}

/// A field that chooses one leaf of a hierarchy through adjacent panels (RC-CASCADER-FIELD-1).
///
/// ```no_run
/// # egui::__run_test_ui(|ui| {
/// # let mut place: Option<Vec<String>> = None;
/// use rusty_components::{CascaderField, CascaderOption};
/// let options = vec![CascaderOption::new("north", "North").children([
///     CascaderOption::new("lake", "Lake Town"),
///     CascaderOption::new("hill", "Hill Town"),
/// ])];
/// CascaderField::new("Place", &mut place).options(&options).show(ui);
/// # });
/// ```
#[must_use = "show it with `.show(ui)`"]
pub struct CascaderField<'a> {
    id_salt: IdSalt,
    label: String,
    value: &'a mut Option<Vec<String>>,
    options: &'a [CascaderOption],
    placeholder: Option<String>,
    description: Option<String>,
    help: crate::FieldHelp,
    layout: LabelLayout,
    required: bool,
    size: Size,
    width: Option<f32>,
    enabled: bool,
    read_only: bool,
    error: Option<String>,
    validation_mode: Option<ValidationMode>,
}

impl<'a> CascaderField<'a> {
    /// A field named `label` holding the chosen path in `value`.
    pub fn new(label: impl Into<String>, value: &'a mut Option<Vec<String>>) -> Self {
        let label = label.into();
        Self {
            id_salt: IdSalt::new(&label),
            label,
            value,
            options: &[],
            placeholder: None,
            description: None,
            help: crate::FieldHelp::default(),
            layout: LabelLayout::default(),
            required: false,
            size: Size::Md,
            width: None,
            enabled: true,
            read_only: false,
            error: None,
            validation_mode: None,
        }
    }

    /// Names the kept state; the label by default.
    pub fn id_salt(mut self, id_salt: impl std::hash::Hash + std::fmt::Debug) -> Self {
        self.id_salt = IdSalt::new(id_salt);
        self
    }

    /// The top-level options.
    pub fn options(mut self, options: &'a [CascaderOption]) -> Self {
        self.options = options;
        self
    }

    /// The trigger's text without a value; "Select an option" by default.
    pub fn placeholder(mut self, placeholder: impl Into<String>) -> Self {
        self.placeholder = Some(placeholder.into());
        self
    }

    /// Help text under the control.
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

    /// Where the label sits.
    pub fn label_layout(mut self, layout: LabelLayout) -> Self {
        self.layout = layout;
        self
    }

    /// Requires a leaf; Delete and Backspace then clear nothing.
    pub fn required(mut self, required: bool) -> Self {
        self.required = required;
        self
    }

    /// The control size.
    pub fn size(mut self, size: Size) -> Self {
        self.size = size;
        self
    }

    /// The field's width.
    pub fn width(mut self, width: f32) -> Self {
        self.width = Some(width);
        self
    }

    /// Disables the trigger.
    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    /// Keeps the trigger focusable but opens nothing.
    pub fn read_only(mut self, read_only: bool) -> Self {
        self.read_only = read_only;
        self
    }

    /// Adds a caller's error message.
    pub fn error(mut self, message: Option<&str>) -> Self {
        self.error = message.map(str::to_owned);
        self
    }

    /// Sets when validation shows.
    pub fn validation_mode(mut self, mode: ValidationMode) -> Self {
        self.validation_mode = Some(mode);
        self
    }

    /// Draws the field.
    pub fn show(self, ui: &mut Ui) -> CascaderFieldResponse {
        let mut field = Field::new(self.label.clone())
            .label_layout(self.layout)
            .required(self.required)
            .size(self.size);
        if let Some(description) = &self.description {
            field = field.description(description.clone());
        }
        field = field.with_help(&self.help);
        if let Some(width) = self.width {
            field = field.width(width);
        }
        let salt = self.id_salt;
        let read_only = self.read_only;
        let response = field.show(ui, salt, |ui, context| {
            let (outcome, validation, actual) = self.control(ui, context.id, context.control_id);
            let report = FieldReport {
                validation,
                note: None,
                control_id: Some(context.control_id),
                read_only,
                actual,
                focus_id: None,
            };
            (outcome, report)
        });
        let outcome = response.inner;
        CascaderFieldResponse {
            response: outcome.response,
            changed: outcome.changed,
            open_changed: outcome.open_changed,
            open: outcome.open,
            load_requested: outcome.load_requested,
            validation: response.validation,
        }
    }

    /// The labels of the chosen path; an id whose option is not known shows as itself.
    fn segments(&self) -> Vec<String> {
        let Some(path) = &*self.value else {
            return Vec::new();
        };
        let known = walk(self.options, path);
        path.iter()
            .enumerate()
            .map(|(index, id)| {
                known
                    .get(index)
                    .map_or_else(|| id.clone(), |option| option.label.clone())
            })
            .collect()
    }

    /// The levels the active path opens: the top level, then each opened branch's children.
    fn levels(&self, active: &[String]) -> Vec<Level<'a>> {
        let mut levels = vec![Level::Options(self.options)];
        let mut current: &'a [CascaderOption] = self.options;
        for id in active {
            let Some(option) = find(current, id).filter(|option| option.is_branch()) else {
                break;
            };
            if let Some(children) = &option.children {
                levels.push(Level::Options(children));
                current = children;
            } else {
                levels.push(if option.load_failed {
                    Level::Failed
                } else {
                    Level::Loading
                });
                break;
            }
        }
        levels
    }

    /// Opens the panels at the chosen value (RC-CASCADER-FIELD-2.1).
    fn open_panels(&self, memory: &mut Memory) {
        memory.open = true;
        memory.requested.clear();
        memory.typed.clear();
        match &*self.value {
            Some(path) if !path.is_empty() => {
                memory.active = path[..path.len() - 1].to_vec();
                memory.pending = Some(Pending {
                    path: path.clone(),
                    into: false,
                });
            }
            _ => {
                memory.active.clear();
                memory.pending = Some(Pending {
                    path: Vec::new(),
                    into: true,
                });
            }
        }
        memory.focus = None;
    }

    /// The trigger, and the open panels.
    #[allow(clippy::too_many_lines)]
    fn control(
        self,
        ui: &mut Ui,
        id: Id,
        trigger_id: Id,
    ) -> (Outcome, Validation, Option<Validation>) {
        let theme = Theme::of(ui);
        let tokens = theme.tokens;
        let memory_id = id.with("cascader");
        let mut memory: Memory = ui.data(|data| data.get_temp(memory_id)).unwrap_or_default();
        let disabled = !self.enabled || !ui.is_enabled();
        let editable = !disabled && !self.read_only;
        let mut outcome = Outcome {
            response: ui.interact(Rect::NOTHING, id.with("none"), Sense::hover()),
            changed: false,
            open_changed: None,
            open: false,
            load_requested: Vec::new(),
        };
        let mut focus_trigger = false;
        if !editable && memory.open {
            memory.open = false;
            outcome.open_changed = Some(false);
        }

        // The trigger: `.ui-cascader-field__trigger { min-width: 12rem; padding: 0 8px }`.
        let height = self.size.control_height(tokens);
        let font = theme.control_font(self.size, Weight::Regular);
        let strong = theme.control_font(self.size, Weight::Strong);
        let segments = self.segments();
        let separator = format!(" {} ", strings::CASCADER_PATH_SEPARATOR);
        let placeholder = self
            .placeholder
            .clone()
            .unwrap_or_else(|| strings::SELECT_PLACEHOLDER.to_owned());
        let mut job = egui::text::LayoutJob::default();
        if segments.is_empty() {
            job.append(
                &placeholder,
                0.0,
                egui::TextFormat::simple(font.clone(), theme.muted()),
            );
        } else {
            let text_color = if disabled {
                theme.muted()
            } else {
                theme.text()
            };
            for (index, segment) in segments.iter().enumerate() {
                if index > 0 {
                    job.append(
                        &separator,
                        0.0,
                        egui::TextFormat::simple(font.clone(), theme.muted()),
                    );
                }
                // The leaf, the part of the path that was chosen, reads strongest.
                let last = index + 1 == segments.len();
                job.append(
                    segment,
                    0.0,
                    egui::TextFormat::simple(
                        if last { strong.clone() } else { font.clone() },
                        text_color,
                    ),
                );
            }
        }
        job.wrap.max_rows = 1;
        job.wrap.break_anywhere = true;
        job.wrap.overflow_character = Some('…');
        let natural = ui.fonts_mut(|fonts| fonts.layout_job(job.clone())).size().x;
        let width = (natural + 18.0).max(192.0).min(ui.available_width());
        job.wrap.max_width = width - 18.0;
        let text = ui.fonts_mut(|fonts| fonts.layout_job(job));
        let top_left = ui.cursor().min;
        let trigger_rect = Rect::from_min_size(top_left, vec2(width, height));
        let frame_shape = ui.painter().add(Shape::Noop);
        let trigger = ui.interact(
            trigger_rect,
            trigger_id,
            if disabled {
                Sense::hover()
            } else {
                Sense::click()
            },
        );
        let label = self.label.clone();
        let current = if segments.is_empty() {
            placeholder.clone()
        } else {
            segments.join(&separator)
        };
        trigger.widget_info(|| {
            let mut info = WidgetInfo::labeled(Role::Button, !disabled, &label);
            info.current_text_value = Some(current.clone());
            info
        });
        if trigger.clicked() && editable {
            if memory.open {
                memory.open = false;
                outcome.open_changed = Some(false);
            } else {
                self.open_panels(&mut memory);
                outcome.open_changed = Some(true);
            }
        }
        // Delete or Backspace clears an optional value (RC-CASCADER-FIELD-1.3).
        if trigger.has_focus() && !memory.open {
            let clear = ui.input_mut(|input| {
                input.consume_key(Modifiers::NONE, Key::Delete)
                    || input.consume_key(Modifiers::NONE, Key::Backspace)
            });
            if clear && !self.required && editable && self.value.is_some() {
                *self.value = None;
                outcome.changed = true;
            }
        }
        if memory.open && ui.input(|input| input.key_pressed(Key::Escape)) {
            memory.open = false;
            outcome.open_changed = Some(false);
            focus_trigger = true;
        }

        if memory.open {
            let panels_outcome = self.panels(ui, id, trigger_rect, &mut memory, &mut outcome);
            if let Some(path) = panels_outcome {
                if self.value.as_ref() != Some(&path) {
                    *self.value = Some(path);
                }
                // Choosing the leaf again chooses it again (RC-CASCADER-FIELD-2.2).
                outcome.changed = true;
                memory.open = false;
                outcome.open_changed = Some(false);
                focus_trigger = true;
            }
        }
        if outcome.open_changed == Some(false) {
            memory.pending = None;
            memory.focus = None;
        }
        if focus_trigger {
            ui.memory_mut(|m| m.request_focus(trigger_id));
        }

        // Validation.
        let mut issues = Vec::new();
        issues.extend(self.error.iter().map(Issue::error));
        let mode = crate::form::field_mode(ui, self.validation_mode);
        let left = trigger.lost_focus() || outcome.open_changed == Some(false);
        if crate::form::starts_showing(mode, outcome.changed, left) {
            memory.shown = true;
        }
        let (validation, actual) = crate::form::split(
            crate::form::shows(ui, mode, memory.shown),
            Validation::decide(self.required, self.value.is_none(), issues, false),
        );

        // Painting the trigger.
        let focused = memory.open || (focus_visible(&trigger) && trigger.has_focus());
        ui.painter().set(
            frame_shape,
            Shape::Vec(control_frame_shapes(
                trigger_rect,
                &theme,
                FrameState {
                    focused,
                    dirty: false,
                    status: validation.status,
                    read_only: self.read_only,
                    disabled,
                },
            )),
        );
        ui.painter().galley(
            pos2(
                trigger_rect.left() + 9.0,
                trigger_rect.center().y - text.size().y / 2.0,
            ),
            text,
            theme.text(),
        );
        ui.allocate_rect(trigger_rect, Sense::hover());
        let expanded = memory.open;
        ui.ctx().accesskit_node_builder(trigger_id, |node| {
            node.set_expanded(expanded);
            node.set_has_popup(egui::accesskit::HasPopup::Dialog);
        });
        outcome.open = memory.open;
        outcome.response = trigger;
        ui.data_mut(|data| data.insert_temp(memory_id, memory));
        (outcome, validation, actual)
    }

    /// Moves a pending focus on as far as the loaded levels allow, asking for the loads it
    /// waits on.
    fn settle_pending(&self, memory: &mut Memory, outcome: &mut Outcome) {
        let Some(pending) = memory.pending.clone() else {
            return;
        };
        let found = walk(self.options, &pending.path);
        // Every branch on the way must be open.
        let branches = pending
            .path
            .len()
            .saturating_sub(usize::from(!pending.into));
        for (level, option) in found.iter().enumerate().take(branches) {
            if option.is_branch() {
                memory.active.truncate(level);
                memory.active.push(option.id.clone());
            }
        }
        // A branch on the way whose children are not there: focus waits on it.
        if let Some((level, waiting)) = found
            .iter()
            .enumerate()
            .take(branches)
            .find(|(_, option)| option.children.is_none())
        {
            let path = pending.path[..=level].to_vec();
            if waiting.has_children && !memory.requested.contains(&path) {
                memory.requested.push(path.clone());
                outcome.load_requested.push(path);
            }
            memory.focus = Some((level, waiting.id.clone()));
            memory.focus_now = true;
            return;
        }
        if found.len() < pending.path.len() {
            // Part of the path is not known: focus what is.
            memory.pending = None;
            if let Some(last) = found.last() {
                memory.focus = Some((found.len() - 1, last.id.clone()));
            } else if let Some(first) = self.options.iter().find(|option| !option.disabled) {
                memory.focus = Some((0, first.id.clone()));
            }
            memory.focus_now = true;
            return;
        }
        memory.pending = None;
        let level_options = if pending.into {
            match found.last() {
                Some(option) => option.children.as_deref().unwrap_or(&[]),
                None => self.options,
            }
        } else {
            &[]
        };
        if pending.into {
            if let Some(first) = level_options.iter().find(|option| !option.disabled) {
                memory.focus = Some((pending.path.len(), first.id.clone()));
            } else if let Some(last) = found.last() {
                memory.focus = Some((pending.path.len() - 1, last.id.clone()));
            }
        } else if let Some(last) = found.last() {
            memory.focus = Some((pending.path.len() - 1, last.id.clone()));
        }
        memory.focus_now = true;
    }

    /// The row of panels; returns the path of a chosen leaf (RC-CASCADER-FIELD-2).
    #[allow(clippy::too_many_lines)]
    fn panels(
        &self,
        ui: &mut Ui,
        id: Id,
        anchor: Rect,
        memory: &mut Memory,
        outcome: &mut Outcome,
    ) -> Option<Vec<String>> {
        let theme = Theme::of(ui);
        self.settle_pending(memory, outcome);
        // Branches shown in this opening whose children are missing load (RC-CASCADER-FIELD-3.1).
        let levels = self.levels(&memory.active);
        for (level, kind) in levels.iter().enumerate() {
            if matches!(kind, Level::Loading) {
                let path = memory.active[..level].to_vec();
                if !memory.requested.contains(&path) {
                    memory.requested.push(path.clone());
                    outcome.load_requested.push(path);
                }
            }
        }
        let float = Float {
            anchor: Some(anchor),
            placement: Placement::BOTTOM.align(PlacementAlign::Start),
            offset: 4.0,
            cross_offset: 0.0,
            flip: true,
            arrow: false,
            max_width: ui.ctx().content_rect().width() - 16.0,
            min_width: 0.0,
            frame: popup_frame(&theme),
        };
        let mut chosen = None;
        let mut moves: Option<Move> = None;
        let mut retry = None;
        let now = ui.input(|input| input.time);
        let focus_now = memory.focus_now;
        memory.focus_now = false;
        let dialog_id = id.with("dialog");
        let label = self.label.clone();
        let ((), rect, _, _) = float.show(ui.ctx(), id.with("popover"), Order::Foreground, |ui| {
            ui.ctx().accesskit_node_builder(dialog_id, |node| {
                node.set_role(Role::Dialog);
                node.set_label(label.clone());
            });
            ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
            egui::ScrollArea::horizontal()
                .id_salt(id.with("row"))
                .auto_shrink([true, true])
                .show(ui, |ui| {
                    ui.horizontal_top(|ui| {
                        ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
                        for (level, kind) in levels.iter().enumerate() {
                            let panel_top = ui.cursor().min;
                            let name = if level == 0 {
                                self.label.clone()
                            } else {
                                walk(self.options, &memory.active[..level])
                                    .last()
                                    .map_or_else(String::new, |option| option.label.clone())
                            };
                            // `.ui-cascader-field__panel { width: 12rem; max-height: 18rem }`.
                            let response = ui
                                .allocate_ui_with_layout(
                                    vec2(192.0, 288.0),
                                    egui::Layout::top_down(egui::Align::Min),
                                    |ui| {
                                        ui.set_width(192.0);
                                        egui::ScrollArea::vertical()
                                            .id_salt(id.with(("panel", level)))
                                            .max_height(288.0)
                                            .auto_shrink([false, true])
                                            .show(ui, |ui| {
                                                // `.ui-cascader-field__listbox { padding: 4px;
                                                // gap: 1px }`.
                                                egui::Frame::new()
                                                    .inner_margin(egui::Margin::same(4))
                                                    .show(ui, |ui| {
                                                        ui.spacing_mut().item_spacing =
                                                            vec2(0.0, 1.0);
                                                        match kind {
                                                            Level::Options(options) => self
                                                                .level_rows(
                                                                    ui,
                                                                    id,
                                                                    level,
                                                                    options,
                                                                    memory,
                                                                    focus_now,
                                                                    now,
                                                                    &mut moves,
                                                                    &mut chosen,
                                                                ),
                                                            Level::Loading => {
                                                                status_line(
                                                                    ui,
                                                                    id.with(("status", level)),
                                                                    strings::LOADING,
                                                                );
                                                            }
                                                            Level::Failed => {
                                                                status_line(
                                                                    ui,
                                                                    id.with(("status", level)),
                                                                    strings::CASCADER_LOAD_FAILED,
                                                                );
                                                                let button = ui.add(
                                                                    Button::new(strings::RETRY)
                                                                        .size(Size::Sm),
                                                                );
                                                                if button.clicked() {
                                                                    retry = Some(
                                                                        memory.active[..level]
                                                                            .to_vec(),
                                                                    );
                                                                }
                                                            }
                                                        }
                                                    });
                                            });
                                    },
                                )
                                .response;
                            let list_id = id.with(("listbox", level));
                            ui.ctx().accesskit_node_builder(list_id, |node| {
                                node.set_role(Role::ListBox);
                                node.set_label(name.clone());
                            });
                            ui.interact(response.rect, list_id, Sense::hover());
                            if level > 0 {
                                ui.painter().vline(
                                    panel_top.x - 0.5,
                                    response.rect.y_range(),
                                    Stroke::new(1.0, theme.border()),
                                );
                            }
                        }
                    });
                });
        });
        if let Some(path) = retry {
            memory.requested.retain(|asked| *asked != path);
            memory.requested.push(path.clone());
            outcome.load_requested.push(path);
        }
        if let Some(step) = moves {
            ui.memory_mut(|m| m.move_focus(egui::FocusDirection::None));
            match step {
                Move::Focus(level, option) => {
                    memory.focus = Some((level, option));
                    memory.focus_now = true;
                }
                Move::Open(level, option, into) => {
                    memory.active.truncate(level);
                    memory.active.push(option.clone());
                    memory.focus = Some((level, option));
                    memory.focus_now = true;
                    if into {
                        let mut path = memory.active.clone();
                        path.truncate(level + 1);
                        memory.pending = Some(Pending { path, into: true });
                    }
                }
            }
        }
        let pressed_outside = ui.input(|input| {
            input.pointer.any_pressed()
                && input
                    .pointer
                    .interact_pos()
                    .is_some_and(|pos| !rect.contains(pos) && !anchor.contains(pos))
        });
        if chosen.is_none() && pressed_outside && outcome.open_changed.is_none() {
            memory.open = false;
            outcome.open_changed = Some(false);
        }
        chosen
    }

    /// One level's options (RC-CASCADER-FIELD-1.2, RC-CASCADER-FIELD-2.1).
    #[allow(clippy::too_many_arguments)]
    fn level_rows(
        &self,
        ui: &mut Ui,
        id: Id,
        level: usize,
        options: &[CascaderOption],
        memory: &mut Memory,
        focus_now: bool,
        now: f64,
        moves: &mut Option<Move>,
        chosen: &mut Option<Vec<String>>,
    ) {
        if options.is_empty() {
            status_line(ui, id.with(("status", level)), strings::NO_RESULTS);
            return;
        }
        let enabled: Vec<usize> = options
            .iter()
            .enumerate()
            .filter(|(_, option)| !option.disabled)
            .map(|(index, _)| index)
            .collect();
        for (index, option) in options.iter().enumerate() {
            let focused = memory
                .focus
                .as_ref()
                .is_some_and(|(at, focus)| *at == level && *focus == option.id);
            let active = memory.active.get(level) == Some(&option.id);
            let chosen_leaf = self.value.as_ref().is_some_and(|path| {
                path.len() == level + 1
                    && path[..level] == memory.active[..level.min(memory.active.len())]
                    && path[level] == option.id
            });
            let row_id = id.with(("option", level, option.id.as_str()));
            let response = option_row(ui, row_id, option, focused, active || chosen_leaf);
            if focused && focus_now {
                response.request_focus();
            }
            if response.clicked() && !option.disabled {
                if option.is_branch() {
                    *moves = Some(Move::Open(level, option.id.clone(), false));
                } else {
                    let mut path = memory.active[..level.min(memory.active.len())].to_vec();
                    path.push(option.id.clone());
                    *chosen = Some(path);
                }
            }
            if !response.has_focus() {
                continue;
            }
            lock_arrows(ui, row_id);
            let position = enabled.iter().position(|at| *at == index);
            let (step, forward, backward, typed) = ui.input_mut(|input| {
                let mut step = None;
                if let Some(position) = position {
                    if input.consume_key(Modifiers::NONE, Key::ArrowDown) {
                        step = enabled.get(position + 1).copied();
                    }
                    if input.consume_key(Modifiers::NONE, Key::ArrowUp) {
                        step = position.checked_sub(1).map(|at| enabled[at]);
                    }
                }
                if input.consume_key(Modifiers::NONE, Key::Home) {
                    step = enabled.first().copied();
                }
                if input.consume_key(Modifiers::NONE, Key::End) {
                    step = enabled.last().copied();
                }
                let forward = input.consume_key(Modifiers::NONE, Key::ArrowRight);
                let backward = input.consume_key(Modifiers::NONE, Key::ArrowLeft);
                let typed: String = input
                    .events
                    .iter()
                    .filter_map(|event| match event {
                        Event::Text(text) if text != " " => Some(text.clone()),
                        _ => None,
                    })
                    .collect();
                (step, forward, backward, typed)
            });
            if let Some(at) = step {
                *moves = Some(Move::Focus(level, options[at].id.clone()));
            } else if forward && option.is_branch() && !option.disabled {
                *moves = Some(Move::Open(level, option.id.clone(), true));
            } else if backward && level > 0 {
                *moves = Some(Move::Focus(level - 1, memory.active[level - 1].clone()));
            } else if !typed.is_empty() {
                // Typeahead: the next option whose label starts with the typed text.
                if now - memory.typed_at > 1.0 {
                    memory.typed.clear();
                }
                memory.typed.push_str(&typed.to_lowercase());
                memory.typed_at = now;
                let typed = memory.typed.clone();
                let next = enabled
                    .iter()
                    .cycle()
                    .skip(position.map_or(0, |at| at + usize::from(typed.chars().count() == 1)))
                    .take(enabled.len())
                    .find(|at| options[**at].label.to_lowercase().starts_with(&typed));
                if let Some(at) = next
                    && *at != index
                {
                    *moves = Some(Move::Focus(level, options[*at].id.clone()));
                }
            }
        }
    }
}

/// A focus move the panels make after drawing.
enum Move {
    /// Focus an option of a level.
    Focus(usize, String),
    /// Open a branch, focusing it, or with `true` moving into its level.
    Open(usize, String, bool),
}

/// Keeps the arrow keys on a focused option rather than egui's directional focus moves.
fn lock_arrows(ui: &Ui, id: Id) {
    ui.memory_mut(|memory| {
        memory.set_focus_lock_filter(
            id,
            egui::EventFilter {
                horizontal_arrows: true,
                vertical_arrows: true,
                ..Default::default()
            },
        );
    });
}

/// A level's loading, failure or empty message (`.ui-cascader-field__status { padding: 8px }`).
fn status_line(ui: &mut Ui, id: Id, text: &str) {
    let theme = Theme::of(ui);
    let galley = galley(
        ui,
        text,
        theme.font(theme.tokens.font_size_md, Weight::Regular),
    );
    let (rect, _) = ui.allocate_exact_size(
        vec2(ui.available_width(), galley.size().y + 16.0),
        Sense::hover(),
    );
    ui.painter().galley(
        pos2(rect.left() + 8.0, rect.top() + 8.0),
        galley,
        theme.muted(),
    );
    let text = text.to_owned();
    ui.ctx().accesskit_node_builder(id, |node| {
        node.set_role(Role::Status);
        node.set_label(text);
    });
    ui.interact(rect, id, Sense::hover());
}

/// An option row: icon, label, description under it and a branch's forward glyph
/// (`.ui-cascader-field__option { min-height: control-height-md; padding: 2px 8px;
/// column-gap: 8px }`).
fn option_row(
    ui: &mut Ui,
    id: Id,
    option: &CascaderOption,
    focused: bool,
    selected: bool,
) -> Response {
    let theme = Theme::of(ui);
    let tokens = theme.tokens;
    let width = ui.available_width();
    let font = theme.control_font(Size::Md, Weight::Regular);
    let icon_size = Size::Md.icon_size(tokens);
    let lead = option.icon.map_or(0.0, |_| icon_size + 8.0);
    let trail = if option.is_branch() { 16.0 + 8.0 } else { 0.0 };
    let text_width = (width - 16.0 - lead - trail).max(20.0);
    let fade = |color| {
        if option.disabled {
            theme.disabled(color)
        } else {
            color
        }
    };
    let layout = |text: &str, font: egui::FontId, color| {
        let mut job = egui::text::LayoutJob::simple(text.to_owned(), font, color, text_width);
        job.wrap.max_width = text_width;
        ui.fonts_mut(|fonts| fonts.layout_job(job))
    };
    let label = layout(&option.label, font, fade(theme.text()));
    let description = option.description.as_deref().map(|text| {
        layout(
            text,
            theme.font(tokens.font_size_sm, Weight::Regular),
            fade(theme.muted()),
        )
    });
    let content = label.size().y + description.as_ref().map_or(0.0, |galley| galley.size().y);
    let height = (content + 4.0).max(Size::Md.control_height(tokens));
    let (rect, _) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
    let sense = if option.disabled {
        Sense::hover()
    } else if focused {
        Sense::click()
    } else {
        Sense::CLICK
    };
    let response = ui.interact(rect, id, sense);
    let name = option.label.clone();
    let branch = option.is_branch();
    response.widget_info(|| {
        WidgetInfo::selected(Role::ListBoxOption, !option.disabled, selected, &name)
    });
    let description_text = option.description.clone();
    ui.ctx().accesskit_node_builder(id, |node| {
        node.set_selected(selected);
        // A branch is described as opening more options, outside its name.
        let mut described = Vec::new();
        if let Some(text) = &description_text {
            described.push(text.clone());
        }
        if branch {
            described.push(strings::CASCADER_OPENS_LEVEL.to_owned());
        }
        if !described.is_empty() {
            node.set_description(described.join(". "));
        }
    });
    let painter = ui.painter();
    let corner = rusty_theme::radius(tokens.radius_sm);
    if selected {
        painter.rect_filled(rect, corner, theme.selected());
    } else if (focused || response.hovered()) && !option.disabled {
        painter.rect_filled(rect, corner, theme.hover());
    }
    if focus_visible(&response) && response.has_focus() {
        crate::common::paint_focus_inset(painter, rect, corner, &theme);
    }
    let top = rect.center().y - content / 2.0;
    let first_line = top + label.size().y / 2.0;
    let mut x = rect.left() + 8.0;
    if let Some(icon) = option.icon {
        icon.paint(
            painter,
            Rect::from_center_size(
                pos2(x + icon_size / 2.0, first_line),
                vec2(icon_size, icon_size),
            ),
            fade(theme.text()),
        );
        x += icon_size + 8.0;
    }
    let label_height = label.size().y;
    painter.galley(pos2(x, top), label, theme.text());
    if let Some(description) = description {
        painter.galley(pos2(x, top + label_height), description, theme.muted());
    }
    if branch {
        // `.ui-cascader-field__branch-icon { width: 16px }`.
        Glyph::ChevronRight.paint(
            painter,
            Rect::from_center_size(pos2(rect.right() - 16.0, first_line), vec2(16.0, 16.0)),
            fade(theme.muted()),
        );
    }
    response
}

struct Outcome {
    response: Response,
    changed: bool,
    open_changed: Option<bool>,
    open: bool,
    load_requested: Vec<Vec<String>>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn walks_known_paths() {
        let options = vec![
            CascaderOption::new("a", "A").children([CascaderOption::new("b", "B")]),
            CascaderOption::new("c", "C").has_children(true),
        ];
        let path = ["a".to_owned(), "b".to_owned()];
        let found: Vec<&str> = walk(&options, &path)
            .iter()
            .map(|option| option.label.as_str())
            .collect();
        assert_eq!(found, ["A", "B"]);
        assert_eq!(walk(&options, &["c".to_owned(), "x".to_owned()]).len(), 1);
        assert!(options[1].is_branch());
        assert!(!CascaderOption::new("d", "D").is_branch());
    }
}
