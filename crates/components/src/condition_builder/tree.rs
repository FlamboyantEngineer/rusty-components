//! The condition tree as plain data, its edits and its matcher (`condition-tree`,
//! RC-CONDITION-BUILDER-1.1, RC-CONDITION-BUILDER-2).

use crate::{
    FilterCondition, FilterField, FilterRecordValue,
    filter::{ConditionTest, system_zone},
};

/// How a group's rules combine.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ConditionCombinator {
    /// Every active rule must match (`and`, "All").
    #[default]
    And,
    /// One active rule must match (`or`, "Any").
    Or,
}

/// A rule: a filter condition with an id (`ConditionRule`).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct ConditionRule {
    /// Identifies the rule in the tree.
    pub id: String,
    /// What it tests.
    pub condition: FilterCondition,
}

/// A group of rules and nested groups (`ConditionGroup`).
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct ConditionGroup {
    /// Identifies the group in the tree.
    pub id: String,
    /// How its rules combine.
    pub combinator: ConditionCombinator,
    /// Its rules and nested groups, in order.
    pub rules: Vec<ConditionNode>,
}

/// A rule or a nested group (`ConditionNode`).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum ConditionNode {
    /// A rule.
    Rule(ConditionRule),
    /// A nested group.
    Group(ConditionGroup),
}

impl ConditionNode {
    /// The node's id.
    #[must_use]
    pub fn id(&self) -> &str {
        match self {
            Self::Rule(rule) => &rule.id,
            Self::Group(group) => &group.id,
        }
    }

    fn ids(&self, out: &mut Vec<String>) {
        match self {
            Self::Rule(rule) => out.push(rule.id.clone()),
            Self::Group(group) => group.ids(out),
        }
    }
}

impl ConditionGroup {
    /// An empty `and` group with `id`.
    #[must_use]
    pub fn new(id: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            combinator: ConditionCombinator::And,
            rules: Vec::new(),
        }
    }

    /// Every id in the group, its own first.
    pub(crate) fn ids(&self, out: &mut Vec<String>) {
        out.push(self.id.clone());
        for node in &self.rules {
            node.ids(out);
        }
    }

    /// The group holding `id` among its own rules, at any depth, and the node's index.
    pub(crate) fn parent_of_mut(&mut self, id: &str) -> Option<(&mut Self, usize)> {
        if let Some(index) = self.rules.iter().position(|node| node.id() == id) {
            return Some((self, index));
        }
        self.rules.iter_mut().find_map(|node| match node {
            ConditionNode::Group(group) => group.parent_of_mut(id),
            ConditionNode::Rule(_) => None,
        })
    }

    /// The group `id`, this one included.
    pub(crate) fn group_mut(&mut self, id: &str) -> Option<&mut Self> {
        if self.id == id {
            return Some(self);
        }
        self.rules.iter_mut().find_map(|node| match node {
            ConditionNode::Group(group) => group.group_mut(id),
            ConditionNode::Rule(_) => None,
        })
    }
}

/// Fresh ids no node of a tree holds: `rule-1`, `rule-2`… past the ones taken.
pub(crate) struct IdSource {
    taken: Vec<String>,
    next: usize,
}

impl IdSource {
    pub(crate) fn new(root: &ConditionGroup) -> Self {
        let mut taken = Vec::new();
        root.ids(&mut taken);
        Self { taken, next: 1 }
    }

    pub(crate) fn next(&mut self, prefix: &str) -> String {
        loop {
            let id = format!("{prefix}-{}", self.next);
            self.next += 1;
            if !self.taken.contains(&id) {
                self.taken.push(id.clone());
                return id;
            }
        }
    }
}

/// A copy of `node` under fresh ids, nested nodes included.
pub(crate) fn copy_node(node: &ConditionNode, ids: &mut IdSource) -> ConditionNode {
    match node {
        ConditionNode::Rule(rule) => ConditionNode::Rule(ConditionRule {
            id: ids.next("rule"),
            condition: rule.condition.clone(),
        }),
        ConditionNode::Group(group) => ConditionNode::Group(ConditionGroup {
            id: ids.next("group"),
            combinator: group.combinator,
            rules: group
                .rules
                .iter()
                .map(|node| copy_node(node, ids))
                .collect(),
        }),
    }
}

/// A compiled node: only active rules and groups that hold one.
enum Compiled {
    Rule { field: String, test: ConditionTest },
    Group { all: bool, nodes: Vec<Compiled> },
}

fn compile(node: &ConditionNode, fields: &[FilterField]) -> Option<Compiled> {
    match node {
        ConditionNode::Rule(rule) => {
            let field = fields
                .iter()
                .find(|field| field.id == rule.condition.field)?;
            rule.condition.is_complete(field).then(|| Compiled::Rule {
                field: field.id.clone(),
                test: ConditionTest::new(&rule.condition, field),
            })
        }
        ConditionNode::Group(group) => compile_group(group, fields),
    }
}

fn compile_group(group: &ConditionGroup, fields: &[FilterField]) -> Option<Compiled> {
    let nodes: Vec<Compiled> = group
        .rules
        .iter()
        .filter_map(|node| compile(node, fields))
        .collect();
    (!nodes.is_empty()).then_some(Compiled::Group {
        all: group.combinator == ConditionCombinator::And,
        nodes,
    })
}

/// A test of records against a condition tree, compiled once (`createConditionMatcher`,
/// RC-CONDITION-BUILDER-2.2): an `and` group needs every active node, an `or` group one; rules
/// missing their value, rules on unknown fields and groups with no active rule are not active, and
/// a tree with none matches every record.
pub struct ConditionMatcher {
    root: Option<Compiled>,
    zone: jiff::tz::TimeZone,
}

impl std::fmt::Debug for ConditionMatcher {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ConditionMatcher")
            .field("active", &self.root.is_some())
            .finish_non_exhaustive()
    }
}

impl ConditionMatcher {
    /// Compiles `group` on `fields`, reading instants in the system's time zone.
    #[must_use]
    pub fn new(group: &ConditionGroup, fields: &[FilterField]) -> Self {
        Self {
            root: compile_group(group, fields),
            zone: system_zone(),
        }
    }

    /// Reads each instant's day in the IANA zone `name` (unknown names keep the zone).
    #[must_use]
    pub fn time_zone(mut self, name: &str) -> Self {
        if let Ok(zone) = jiff::tz::TimeZone::get(name) {
            self.zone = zone;
        }
        self
    }

    /// Whether the record matches, reading each active rule's field with `value_of(field_id)`.
    pub fn matches(&self, mut value_of: impl FnMut(&str) -> FilterRecordValue) -> bool {
        self.root
            .as_ref()
            .is_none_or(|root| self.test(root, &mut value_of))
    }

    fn test(&self, node: &Compiled, value_of: &mut impl FnMut(&str) -> FilterRecordValue) -> bool {
        match node {
            Compiled::Rule { field, test } => test.test(&value_of(field), &self.zone),
            Compiled::Group { all: true, nodes } => {
                nodes.iter().all(|node| self.test(node, value_of))
            }
            Compiled::Group { all: false, nodes } => {
                nodes.iter().any(|node| self.test(node, value_of))
            }
        }
    }
}
