# Condition builder

Reference: ui-components `specs/CONDITION-BUILDER.md`, `labs/reference/condition-builder.css`.

Not ported: `showActionButtons={false}` (menu buttons are always drawn), `menuIcons`, long touch
and the Context Menu key or Shift+F10 (a secondary click opens the context menu), uncontrolled
`defaultValue` (the caller owns the tree), drawing only the edited rule again (egui redraws every
frame), caller attributes and hook classes. Rules share the filter bar's value controls, so they
carry its limits ([FILTER-BAR.md](FILTER-BAR.md)).

## RC-CONDITION-BUILDER-1 Tree and editing

- **1.1** The tree is a root `ConditionGroup` (`id`, `combinator` `And` or `Or`, `rules`) whose
  `rules` hold, in order, `ConditionNode::Rule(ConditionRule { id, condition })` (a filter
  condition with an id) and `ConditionNode::Group` nested groups. `ConditionGroup::new(id)` is an
  empty `And` group. `ConditionBuilder::new(id, &fields, &mut root)` edits the caller's tree in
  place and reports `changed`; every node keeps its id, and nodes the builder adds, and every node
  of a copy it makes, take ids (`rule-n`, `group-n`) that no node of the current tree holds.
- **1.2** Each group starts with a segmented choice named "Match" between All (`And`) and Any
  (`Or`), lists its rules and nested groups in order, or "No rules yet." while it holds none, then
  ends with "Add rule" and, while its depth (1 at the root) is below `max_depth` (3 by default),
  "Add group". Nested groups are framed with an accent border, `Or` groups with a warning one.
- **1.3** Each rule draws a compact field select (150 pixels), then the operator select and value
  control of the field's kind as the filter bar's editor draws them (RC-FILTER-BAR-2.2), labelled
  for assistive technology only, then its menu; on a narrow builder the controls wrap. `now` is the clock
  of its date fields. Choosing
  another field starts the rule over with that field's first operator and empty value, keeping its
  id. A rule on a field not in `fields` draws only its field select (showing no field) and menu.
- **1.4** "Add rule" appends a rule on the first field with its first operator, and "Add group" an
  `And` group holding one such rule; focus moves to the new rule's field select.
- **1.5** Each rule and nested group has a menu ("Actions", an ellipsis icon button) to move it up
  or down among its siblings (disabled at either end), duplicate it after itself under new ids,
  nested nodes included, and delete it. After a move focus returns to the moved node's menu
  button, after a duplicate to the copy's field select (or its first rule's), and after a delete
  to the "Add rule" button of the group that held the node.
- **1.6** A rule shows a message under its controls that describes it and marks it invalid: the
  message `validate(rule)` returns, or else "Enter a value." for a rule missing its value, or
  "<id> is no longer available" for a rule whose field `fields` no longer lists.
- **1.8** A secondary click on a rule or nested group opens the same actions as a context menu,
  the innermost node's only.
- **1.9** With `read_only(true)` the rules can be read, not changed: their fields and
  the "Match" choices are read-only and take focus, and the add buttons, the menus, the context menus and the
  Alt+Arrow keys are off.

## RC-CONDITION-BUILDER-2 Matching

- **2.1** `ConditionMatcher::new(&group, &fields).matches(|field_id| value)` matches a record that
  matches every active node of an `And` group or one of an `Or` group, testing rules as
  `matches_filter_condition` does (RC-FILTER-BAR-3.1) and nested groups recursively. Rules missing
  their value, rules on unknown fields and groups holding no active rule are not active; a group
  with no active node matches every record.
- **2.2** The matcher compiles the active nodes once, so testing a record reads only the values of
  active rules; `.time_zone(name)` reads instants as `FilterMatcher` does (RC-FILTER-BAR-3.2).

## RC-CONDITION-BUILDER-3 Accessibility

- **3.1** The builder is a group named by `label`, or else "Conditions"; each nested group is a
  group named "Group", and each rule a group named "Rule n" from its position among its
  siblings, described by its message.
- **3.2** Alt+Arrow Up and Alt+Arrow Down on a node's menu button move the node among its siblings
  without opening the menu, keeping focus on the button; at either end the key does nothing.
