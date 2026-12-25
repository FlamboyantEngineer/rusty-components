//! Condition builder: a boolean expression edited as a tree of groups that match all or any of
//! their rules, sharing the filter bar's fields, operators and value controls
//! (`specs/CONDITION-BUILDER.md`, after ui-components' `ConditionBuilder`).

mod tree;

use std::fmt;

use egui::{Align, Frame, Id, IdSalt, Key, Margin, Rect, Response, Sense, Stroke, Ui, UiBuilder};
use rusty_theme::{Size, Theme, Weight};

pub use tree::{
    ConditionCombinator, ConditionGroup, ConditionMatcher, ConditionNode, ConditionRule,
};
use tree::{IdSource, copy_node};

use crate::common::memory;
use crate::common::{access::accesskit_node, setters};
use crate::{
    Button, Density, DropdownMenu, FilterCondition, FilterField, Glyph, LabelLayout, MenuItem,
    PickerOption, SegmentedChoice, SelectField, Variant,
    common::{reorder::alt_step, row_with_trail},
    context_menu,
    filter::editor::{EditorLayout, condition_fields},
    strings,
};

/// A caller's check of a rule: a message keeps it invalid.
type Validate<'a> = Box<dyn Fn(&ConditionRule) -> Option<String> + 'a>;

/// What the reader asked for this frame, applied once the tree has drawn.
#[derive(Clone, Debug)]
enum Action {
    AddRule(String),
    AddGroup(String),
    Move(String, isize),
    Duplicate(String),
    Delete(String),
}

/// Where focus goes next frame.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Target {
    /// A rule's field select, or a group's first rule's.
    Field,
    /// A node's menu button.
    Menu,
    /// A group's add-rule button.
    AddRule,
}

/// What a builder keeps between frames.
#[derive(Clone, Debug, Default)]
struct BuilderMemory {
    focus: Option<(String, Target)>,
}

/// What [`ConditionBuilder::show`] reports.
#[derive(Debug)]
pub struct ConditionBuilderResponse {
    /// The builder.
    pub response: Response,
    /// The tree changed this frame (`onChange`).
    pub changed: bool,
}

/// A tree of conditions, as ui-components' `ConditionBuilder` (RC-CONDITION-BUILDER-1).
#[must_use = "show it with `.show(ui)`"]
pub struct ConditionBuilder<'a> {
    id_salt: IdSalt,
    fields: &'a [FilterField],
    root: &'a mut ConditionGroup,
    max_depth: usize,
    label: Option<String>,
    validate: Option<Validate<'a>>,
    now: Option<f64>,
    read_only: bool,
}

impl fmt::Debug for ConditionBuilder<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ConditionBuilder")
            .field("root", &self.root)
            .field("max_depth", &self.max_depth)
            .finish_non_exhaustive()
    }
}

/// Everything a node draws with.
struct Scope<'s, 'a> {
    id: Id,
    theme: Theme,
    fields: &'a [FilterField],
    max_depth: usize,
    validate: Option<&'s Validate<'a>>,
    now: Option<f64>,
    read_only: bool,
    focus: Option<(String, Target)>,
    actions: Vec<Action>,
    changed: bool,
}

/// A node's place among its siblings.
#[derive(Clone, Copy, Debug)]
struct Place {
    position: usize,
    count: usize,
}

impl<'a> ConditionBuilder<'a> {
    /// A builder editing `root` on `fields`, its kept state named by `id_salt`.
    pub fn new(
        id_salt: impl std::hash::Hash + fmt::Debug,
        fields: &'a [FilterField],
        root: &'a mut ConditionGroup,
    ) -> Self {
        Self {
            id_salt: IdSalt::new(id_salt),
            fields,
            root,
            max_depth: 3,
            label: None,
            validate: None,
            now: None,
            read_only: false,
        }
    }

    /// The deepest level a group may be added at; 3 by default, the root being 1.
    pub fn max_depth(mut self, depth: usize) -> Self {
        self.max_depth = depth.max(1);
        self
    }

    setters! {
        /// Names the builder's group; "Conditions" by default.
        label(label: impl Into<String>) = Some(label.into());
        /// Checks each rule; a message shows under it and marks it invalid (RC-CONDITION-BUILDER-1.6).
        validate(validate: impl Fn(&ConditionRule) -> Option<String> + 'a)
            = Some(Box::new(validate));
        /// The clock, in seconds since 1970 on the local wall clock, for the date editors: their
        /// calendars open on today's month, mark today and offer it ([`crate::DateTimeField::now`]).
        now(now: f64) = Some(now);
        /// Shows the rules without letting the reader change them: their fields are read-only, and
        /// the buttons, menus and keys are off (RC-CONDITION-BUILDER-1.9).
        read_only(read_only: bool) = read_only;
    }

    /// Draws the builder.
    pub fn show(self, ui: &mut Ui) -> ConditionBuilderResponse {
        let id = ui.make_persistent_id(self.id_salt);
        let mut memory: BuilderMemory = memory::load(ui.ctx(), id).unwrap_or_default();
        let label = self.label.unwrap_or_else(|| strings::CONDITIONS.to_owned());
        let mut scope = Scope {
            id,
            theme: Theme::of(ui),
            fields: self.fields,
            max_depth: self.max_depth,
            validate: self.validate.as_ref(),
            now: self.now,
            // A locked form around it keeps the rules (RC-FORM-1.13).
            read_only: self.read_only || crate::form::read_only(ui),
            focus: memory.focus.take(),
            actions: Vec::new(),
            changed: false,
        };
        let root = self.root;
        let response = ui
            .scope_builder(UiBuilder::new().id_salt(id), |ui| {
                accesskit_node(ui.ctx(), ui.unique_id(), &mut |node| {
                    node.set_role(egui::accesskit::Role::Group);
                    node.set_label(label.clone());
                });
                group(ui, &mut scope, root, 1, None);
            })
            .response;
        if scope.read_only {
            scope.actions.clear();
        }
        let mut changed = scope.changed;
        for action in std::mem::take(&mut scope.actions) {
            changed = true;
            memory.focus = apply(root, self.fields, action);
        }
        if changed || memory.focus.is_some() {
            ui.ctx().request_repaint();
        }
        memory::store(ui.ctx(), id, memory);
        ConditionBuilderResponse {
            response: crate::common::marked(response, changed),
            changed,
        }
    }
}

/// A new rule on the first field, with its first operator and empty value.
fn new_rule(fields: &[FilterField], ids: &mut IdSource) -> ConditionRule {
    ConditionRule {
        id: ids.next("rule"),
        condition: fields.first().map_or_else(
            || FilterCondition {
                field: String::new(),
                operator: crate::FilterOperator::Equals,
                value: crate::FilterValue::Null,
            },
            FilterCondition::new,
        ),
    }
}

/// Applies an action to the tree and says where focus goes (RC-CONDITION-BUILDER-1.4, 1.5).
fn apply(
    root: &mut ConditionGroup,
    fields: &[FilterField],
    action: Action,
) -> Option<(String, Target)> {
    let mut ids = IdSource::new(root);
    match action {
        Action::AddRule(group) => {
            let rule = new_rule(fields, &mut ids);
            let focus = rule.id.clone();
            root.group_mut(&group)?
                .rules
                .push(ConditionNode::Rule(rule));
            Some((focus, Target::Field))
        }
        Action::AddGroup(group) => {
            let rule = new_rule(fields, &mut ids);
            let focus = rule.id.clone();
            let nested = ConditionGroup {
                id: ids.next("group"),
                combinator: ConditionCombinator::And,
                rules: vec![ConditionNode::Rule(rule)],
            };
            root.group_mut(&group)?
                .rules
                .push(ConditionNode::Group(nested));
            Some((focus, Target::Field))
        }
        Action::Move(id, delta) => {
            let (parent, index) = root.parent_of_mut(&id)?;
            let target = index.checked_add_signed(delta)?;
            if target < parent.rules.len() {
                parent.rules.swap(index, target);
            }
            Some((id, Target::Menu))
        }
        Action::Duplicate(id) => {
            let (parent, index) = root.parent_of_mut(&id)?;
            let copy = copy_node(parent.rules.get(index)?, &mut ids);
            let focus = first_rule(&copy);
            parent.rules.insert(index + 1, copy);
            Some((focus, Target::Field))
        }
        Action::Delete(id) => {
            let (parent, index) = root.parent_of_mut(&id)?;
            parent.rules.remove(index);
            Some((parent.id.clone(), Target::AddRule))
        }
    }
}

/// The id of a node's first rule, or the node's own when it holds none.
fn first_rule(node: &ConditionNode) -> String {
    match node {
        ConditionNode::Rule(rule) => rule.id.clone(),
        ConditionNode::Group(group) => group
            .rules
            .first()
            .map_or_else(|| group.id.clone(), first_rule),
    }
}

/// Takes the focus target for `id` when it is `target`.
fn takes(scope: &mut Scope<'_, '_>, id: &str, target: &Target) -> bool {
    let hit = scope
        .focus
        .as_ref()
        .is_some_and(|(node, what)| node == id && what == target);
    if hit {
        scope.focus = None;
    }
    hit
}

/// `.ui-condition-builder__group`: the combinator (and a nested group's menu), its rules and
/// nested groups 6 apart, or "No rules yet.", then the add buttons; nested groups are framed.
fn group(
    ui: &mut Ui,
    scope: &mut Scope<'_, '_>,
    group: &mut ConditionGroup,
    depth: usize,
    place: Option<Place>,
) {
    let theme = scope.theme;
    let tokens = theme.tokens;
    let nested = depth > 1;
    let tone = match group.combinator {
        ConditionCombinator::And => theme.accent(),
        ConditionCombinator::Or => tokens.warning.color(),
    };
    let frame = if nested {
        // `padding: 8px 10px`, a border toned by the combinator, the surface fill.
        Frame::new()
            .inner_margin(Margin::symmetric(10, 8))
            .stroke(Stroke::new(
                1.0,
                Theme::mix(theme.border(), tone, tokens.tint_border),
            ))
            .fill(theme.surface())
            .corner_radius(rusty_theme::radius(tokens.radius))
    } else {
        Frame::new()
    };
    let group_id = group.id.clone();
    let rect_id = scope.id.with(("node-rect", &group_id));
    let last_rect: Option<Rect> = memory::load(ui.ctx(), rect_id);
    let background = last_rect
        .filter(|_| nested)
        .map(|rect| ui.interact(rect, scope.id.with(("node", &group_id)), Sense::CLICK));
    let inner = frame.show(ui, |ui| {
        ui.set_width(ui.available_width());
        if nested {
            accesskit_node(ui.ctx(), ui.unique_id(), &mut |node| {
                node.set_role(egui::accesskit::Role::Group);
                node.set_label(strings::CONDITION_GROUP);
            });
        }
        // `.ui-condition-builder__group { gap: 8px }`.
        ui.spacing_mut().item_spacing.y = 8.0;
        let header_id = scope.id.with(("header", &group_id));
        let mut combinator_changed = false;
        let read_only = scope.read_only;
        row_with_trail(
            ui,
            header_id,
            Align::Center,
            0.0,
            8.0,
            |ui| {
                // A row, where the switch is as wide as its options.
                ui.horizontal(|ui| {
                    let before = group.combinator;
                    ui.add(
                        SegmentedChoice::new(
                            &mut group.combinator,
                            [
                                (ConditionCombinator::And, strings::COMBINATOR_AND),
                                (ConditionCombinator::Or, strings::COMBINATOR_OR),
                            ],
                        )
                        .label(strings::CONDITION_COMBINATOR)
                        .read_only(read_only)
                        .size(Size::Sm),
                    );
                    combinator_changed = group.combinator != before;
                });
            },
            |ui| {
                if let Some(place) = place {
                    actions_menu(ui, scope, &group_id, place);
                }
            },
        );
        scope.changed |= combinator_changed;
        if group.rules.is_empty() {
            ui.label(crate::common::rich_body(ui, strings::NO_RULES).color(theme.muted()));
        } else {
            ui.scope(|ui| {
                // `.ui-condition-builder__rules { gap: 6px }`.
                ui.spacing_mut().item_spacing.y = 6.0;
                let count = group.rules.len();
                for (position, node) in group.rules.iter_mut().enumerate() {
                    let place = Place { position, count };
                    match node {
                        ConditionNode::Rule(rule) => rule_row(ui, scope, rule, place),
                        ConditionNode::Group(child) => {
                            self::group(ui, scope, child, depth + 1, Some(place));
                        }
                    }
                }
            });
        }
        // `.ui-condition-builder__add-rule, .ui-condition-builder__add-group { color:
        // var(--ref-accent-ink) }`.
        let ink = theme.accent_ink();
        // `.ui-condition-builder__group-actions { gap: 4px }`.
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            let add = ui.add(
                Button::new(strings::ADD_RULE)
                    .content_color(ink)
                    .start_glyph(Glyph::Plus)
                    .variant(Variant::Ghost)
                    .size(Size::Sm)
                    .enabled(!read_only),
            );
            if takes(scope, &group_id, &Target::AddRule) {
                add.request_focus();
            }
            if add.clicked() {
                scope.actions.push(Action::AddRule(group_id.clone()));
            }
            if depth < scope.max_depth
                && ui
                    .add(
                        Button::new(strings::ADD_GROUP)
                            .content_color(ink)
                            .start_glyph(Glyph::Plus)
                            .variant(Variant::Ghost)
                            .size(Size::Sm)
                            .enabled(!read_only),
                    )
                    .clicked()
            {
                scope.actions.push(Action::AddGroup(group_id.clone()));
            }
        });
    });
    remember_rect(ui, rect_id, inner.response.rect);
    if let (Some(background), Some(place)) = (background, place) {
        node_context_menu(&background, scope, &group_id, place);
    }
}

fn remember_rect(ui: &Ui, id: Id, rect: Rect) {
    let last: Option<Rect> = memory::load(ui.ctx(), id);
    if last != Some(rect) {
        memory::store(ui.ctx(), id, rect);
        crate::common::lay_out_again(ui.ctx(), last.is_none(), "a condition measured");
    }
}

/// `.ui-condition-builder__rule`: the field select, the operator and value controls, the menu,
/// and the rule's message under them; a group named "Rule n".
fn rule_row(ui: &mut Ui, scope: &mut Scope<'_, '_>, rule: &mut ConditionRule, place: Place) {
    let theme = scope.theme;
    let tokens = theme.tokens;
    let rule_id = rule.id.clone();
    let rect_id = scope.id.with(("node-rect", &rule_id));
    let last_rect: Option<Rect> = memory::load(ui.ctx(), rect_id);
    let background =
        last_rect.map(|rect| ui.interact(rect, scope.id.with(("node", &rule_id)), Sense::CLICK));
    let field = scope
        .fields
        .iter()
        .find(|field| field.id == rule.condition.field);
    let message = scope
        .validate
        .and_then(|validate| validate(rule))
        .or_else(|| match field {
            None => Some(strings::condition_field_unavailable(&rule.condition.field)),
            Some(field) if !rule.condition.is_complete(field) => {
                Some(strings::CONDITION_INCOMPLETE.to_owned())
            }
            Some(_) => None,
        });
    let take_field = takes(scope, &rule_id, &Target::Field);
    let inner = ui.scope(|ui| {
        accesskit_node(ui.ctx(), ui.unique_id(), &mut |node| {
            node.set_role(egui::accesskit::Role::Group);
            node.set_label(strings::condition_rule(place.position + 1));
            if let Some(message) = &message {
                node.set_description(message.as_str());
                node.set_invalid(egui::accesskit::Invalid::True);
            }
        });
        ui.spacing_mut().item_spacing.y = 4.0;
        let menu_room = Size::Sm.control_height(tokens);
        let available = ui.available_width();
        let (scope_id, fields, now) = (scope.id, scope.fields, scope.now);
        let read_only = scope.read_only;
        let mut edited = false;
        row_with_trail(
            ui,
            scope_id.with(("rule-row", &rule_id)),
            Align::Min,
            0.0,
            6.0,
            |ui| {
                // `.ui-condition-builder__rule { flex-wrap: wrap; align-items: flex-start }`.
                let wrap = egui::Layout::left_to_right(Align::Min).with_main_wrap(true);
                let start = egui::vec2(ui.available_width(), Size::Md.control_height(tokens));
                ui.allocate_ui_with_layout(start, wrap, |ui| {
                    // `.ui-condition-builder__rule { gap: 6px }`.
                    ui.spacing_mut().item_spacing = egui::vec2(6.0, 6.0);
                    // `.ui-condition-builder__field, __operator { flex: 0 0 150px }`.
                    let mut chosen = field.map(|field| field.id.clone());
                    let select =
                        SelectField::single(strings::FILTER_FIELD, &mut chosen)
                            .id_salt((&rule_id, "field"))
                            .label_layout(LabelLayout::ControlOnly)
                            .density(Density::Compact)
                            .read_only(read_only)
                            .width(150.0)
                            .options(fields.iter().map(|field| {
                                PickerOption::new(field.id.clone(), field.label.clone())
                            }))
                            .show(ui);
                    if take_field {
                        select.response.request_focus();
                    }
                    // Choosing another field starts the rule over, keeping its id.
                    if let Some(next) =
                        chosen.and_then(|id| fields.iter().find(|field| field.id == id))
                        && field.is_none_or(|field| field.id != next.id)
                    {
                        rule.condition = FilterCondition::new(next);
                        edited = true;
                        return;
                    }
                    let Some(field) = field else { return };
                    // `.ui-condition-builder__value { flex: 1 1 180px }`.
                    let value_width =
                        (available - menu_room - 150.0 - 150.0 - 4.0 * 6.0).max(180.0);
                    edited |= condition_fields(
                        ui,
                        scope_id.with(("rule-fields", &rule_id)),
                        field,
                        &mut rule.condition,
                        EditorLayout {
                            label_layout: LabelLayout::ControlOnly,
                            operator_width: 150.0,
                            width: value_width,
                            density: Density::Compact,
                            gap: 6.0,
                            read_only,
                            now,
                        },
                    );
                });
            },
            |ui| actions_menu(ui, scope, &rule_id, place),
        );
        scope.changed |= edited;
        if let Some(message) = &message {
            // `.ui-condition-builder__message`: danger, small.
            ui.label(
                crate::common::rich(
                    &theme,
                    message,
                    theme.font(tokens.font_size_sm, Weight::Regular),
                )
                .color(tokens.danger.color()),
            );
        }
    });
    remember_rect(ui, rect_id, inner.response.rect);
    if let Some(background) = background {
        node_context_menu(&background, scope, &rule_id, place);
    }
}

/// The node's actions, as menu rows; returns the chosen one.
fn menu_rows(menu: &mut crate::Menu<'_>, id: &str, place: Place) -> Option<Action> {
    let mut chosen = None;
    let first = place.position == 0;
    let last = place.position + 1 >= place.count;
    if menu
        .add(MenuItem::new(strings::MOVE_UP).enabled(!first))
        .clicked()
    {
        chosen = Some(Action::Move(id.to_owned(), -1));
    }
    if menu
        .add(MenuItem::new(strings::MOVE_DOWN).enabled(!last))
        .clicked()
    {
        chosen = Some(Action::Move(id.to_owned(), 1));
    }
    if menu.add(MenuItem::new(strings::DUPLICATE)).clicked() {
        chosen = Some(Action::Duplicate(id.to_owned()));
    }
    if menu.add(MenuItem::new(strings::DELETE)).clicked() {
        chosen = Some(Action::Delete(id.to_owned()));
    }
    chosen
}

/// `.ui-condition-builder__actions`: a small icon menu named "Actions"; Alt+Arrow Up and Down on
/// it move the node without opening it (RC-CONDITION-BUILDER-3.2).
fn actions_menu(ui: &mut Ui, scope: &mut Scope<'_, '_>, id: &str, place: Place) {
    let button_id_key = scope.id.with(("menu-button", id));
    let button_id: Option<Id> = memory::load(ui.ctx(), button_id_key);
    if !scope.read_only
        && let Some(button_id) = button_id
        && ui.memory(|memory| memory.has_focus(button_id))
    {
        match alt_step(ui, Key::ArrowUp, Key::ArrowDown) {
            Some(false) if place.position > 0 => {
                scope.actions.push(Action::Move(id.to_owned(), -1));
            }
            Some(true) if place.position + 1 < place.count => {
                scope.actions.push(Action::Move(id.to_owned(), 1));
            }
            Some(_) | None => {}
        }
    }
    let (button, chosen) = DropdownMenu::from_button(
        Button::icon(Glyph::EllipsisHorizontal, strings::CONDITION_ACTIONS)
            .variant(Variant::Ghost)
            .size(Size::Sm)
            .enabled(!scope.read_only),
    )
    .chevron(false)
    .size(Size::Sm)
    .show(ui, |menu| menu_rows(menu, id, place));
    if button_id != Some(button.id) {
        memory::store(ui.ctx(), button_id_key, button.id);
    }
    if takes(scope, id, &Target::Menu) {
        button.request_focus();
    }
    if let Some(action) = chosen.flatten() {
        scope.actions.push(action);
    }
}

/// The same actions as a context menu on the node (RC-CONDITION-BUILDER-1.8).
fn node_context_menu(response: &Response, scope: &mut Scope<'_, '_>, id: &str, place: Place) {
    if !scope.read_only
        && let Some(Some(action)) = context_menu(response, |menu| menu_rows(menu, id, place))
    {
        scope.actions.push(action);
    }
}
