//! The form layout tree: plain nodes a host maps its schema to, the rules that check them and the
//! edits the designer makes (RC-FORM-LAYOUT-1, after ui-components' `form-layout-tree.ts`).
//!
//! Every edit changes the layout in place and keeps each node it does not change, with its id and
//! the host's `data`.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::sync::Arc;

/// One node of a form layout: a container of other nodes, or a leaf such as a field
/// (`FormLayoutNode`).
#[derive(Clone, Debug, PartialEq)]
pub struct FormLayoutNode<D = ()> {
    /// Unique within the layout; the host's own id, kept through every edit.
    pub id: String,
    /// The node's type, a key of the layout's [`FormLayoutTypes`] (`type`).
    pub kind: String,
    /// The node's name in the designer and its announcements; the type's label by default.
    pub label: Option<String>,
    /// A container's nodes, in order. Only container types hold children.
    pub children: Option<Vec<FormLayoutNode<D>>>,
    /// A grid container's column count; two by default.
    pub columns: Option<usize>,
    /// A locked node is neither moved nor removed by the designer (`isLocked`).
    pub locked: bool,
    /// The host's domain metadata, carried untouched.
    pub data: Option<D>,
}

impl<D> FormLayoutNode<D> {
    /// A leaf `id` of type `kind`.
    pub fn new(id: impl Into<String>, kind: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            kind: kind.into(),
            label: None,
            children: None,
            columns: None,
            locked: false,
            data: None,
        }
    }

    /// Names the node.
    #[must_use]
    pub fn label(mut self, label: impl Into<String>) -> Self {
        self.label = Some(label.into());
        self
    }

    /// Gives the node children, which makes it a container's node.
    #[must_use]
    pub fn children(mut self, children: impl IntoIterator<Item = Self>) -> Self {
        self.children = Some(children.into_iter().collect());
        self
    }

    /// A grid's column count.
    #[must_use]
    pub fn columns(mut self, columns: usize) -> Self {
        self.columns = Some(columns);
        self
    }

    /// Locks the node.
    #[must_use]
    pub fn locked(mut self, locked: bool) -> Self {
        self.locked = locked;
        self
    }

    /// The host's metadata.
    #[must_use]
    pub fn data(mut self, data: D) -> Self {
        self.data = Some(data);
        self
    }
}

/// How a container lays out its children: in a column, in a row, or in a grid of `columns`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Arrangement {
    /// One under another.
    Stack,
    /// Side by side in equal columns.
    Row,
    /// In a grid of the node's `columns`.
    Grid,
}

type Accepts = Arc<dyn Fn(&str) -> bool + Send + Sync>;

/// One type of node: its name and, for a container, its arrangement and which children it takes
/// (`FormLayoutType`). Leaves are drawn by the host; containers by the layout.
#[derive(Clone)]
pub struct FormLayoutType {
    label: String,
    arrangement: Option<Arrangement>,
    accepts: Option<Accepts>,
}

impl fmt::Debug for FormLayoutType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("FormLayoutType")
            .field("label", &self.label)
            .field("arrangement", &self.arrangement)
            .finish_non_exhaustive()
    }
}

impl FormLayoutType {
    /// A leaf type, such as a field, named `label`.
    pub fn leaf(label: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            arrangement: None,
            accepts: None,
        }
    }

    /// A container type named `label`, laying out its children by `arrangement`.
    pub fn container(label: impl Into<String>, arrangement: Arrangement) -> Self {
        Self {
            label: label.into(),
            arrangement: Some(arrangement),
            accepts: None,
        }
    }

    /// Which child types the container takes; every type by default.
    #[must_use]
    pub fn accepts(mut self, accepts: impl Fn(&str) -> bool + Send + Sync + 'static) -> Self {
        self.accepts = Some(Arc::new(accepts));
        self
    }

    /// The type's name.
    pub fn label_of(&self) -> &str {
        &self.label
    }

    /// The container's arrangement; `None` for a leaf.
    pub fn arrangement(&self) -> Option<Arrangement> {
        self.arrangement
    }

    fn takes(&self, kind: &str) -> bool {
        self.arrangement.is_some() && self.accepts.as_ref().is_none_or(|accepts| accepts(kind))
    }
}

/// A layout's types by key, and which types the top level takes (`FormLayoutTypes` and
/// `rootAccepts`).
#[derive(Clone, Default)]
pub struct FormLayoutTypes {
    types: BTreeMap<String, FormLayoutType>,
    root_accepts: Option<Accepts>,
}

impl fmt::Debug for FormLayoutTypes {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("FormLayoutTypes")
            .field("types", &self.types)
            .finish_non_exhaustive()
    }
}

impl FormLayoutTypes {
    /// No types yet.
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds the type `key`.
    #[must_use]
    pub fn with(mut self, key: impl Into<String>, kind: FormLayoutType) -> Self {
        self.types.insert(key.into(), kind);
        self
    }

    /// Which types the top level takes; every type by default.
    #[must_use]
    pub fn root_accepts(mut self, accepts: impl Fn(&str) -> bool + Send + Sync + 'static) -> Self {
        self.root_accepts = Some(Arc::new(accepts));
        self
    }

    /// The type `key` names.
    pub fn get(&self, key: &str) -> Option<&FormLayoutType> {
        self.types.get(key)
    }

    /// The name a node goes by: its own label, else its type's, else its type key.
    pub fn label_of<'a, D>(&'a self, node: &'a FormLayoutNode<D>) -> &'a str {
        node.label
            .as_deref()
            .or_else(|| self.get(&node.kind).map(FormLayoutType::label_of))
            .unwrap_or(&node.kind)
    }

    /// The arrangement of a node's type, if it is a container.
    pub fn arrangement_of<D>(&self, node: &FormLayoutNode<D>) -> Option<Arrangement> {
        self.get(&node.kind).and_then(FormLayoutType::arrangement)
    }

    fn root_takes(&self, kind: &str) -> bool {
        self.root_accepts
            .as_ref()
            .is_none_or(|accepts| accepts(kind))
    }
}

/// Where a node goes: into the container `parent` (the top level when `None`), at `index`
/// (`FormLayoutPlace`).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct FormLayoutPlace {
    /// The container's id; `None` for the top level.
    pub parent: Option<String>,
    /// The index among its children.
    pub index: usize,
}

impl FormLayoutPlace {
    /// The place `index` in `parent`.
    pub fn new(parent: Option<&str>, index: usize) -> Self {
        Self {
            parent: parent.map(str::to_owned),
            index,
        }
    }
}

/// Where a node sits: its container (`None` at the top level) and its index there.
#[derive(Clone, Copy, Debug)]
pub struct FormLayoutLocation<'a, D> {
    /// The node.
    pub node: &'a FormLayoutNode<D>,
    /// Its container's id.
    pub parent: Option<&'a str>,
    /// Its index among its siblings.
    pub index: usize,
}

/// Why a layout breaks the rules (`FormLayoutIssueReason`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum FormLayoutIssueReason {
    /// An id seen before.
    DuplicateId,
    /// A type the layout's types lack.
    UnknownType,
    /// Children on a type without an arrangement.
    NotContainer,
    /// A node its container, or the top level, refuses.
    Placement,
}

/// A rule the node `id` breaks (`FormLayoutIssue`).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct FormLayoutIssue {
    /// The node's id.
    pub id: String,
    /// The rule it breaks.
    pub reason: FormLayoutIssueReason,
}

/// Finds the node `id` names, with its place (`findFormLayoutNode`).
pub fn find_form_layout_node<'a, D>(
    layout: &'a [FormLayoutNode<D>],
    id: &str,
) -> Option<FormLayoutLocation<'a, D>> {
    fn find<'a, D>(
        nodes: &'a [FormLayoutNode<D>],
        id: &str,
        parent: Option<&'a str>,
    ) -> Option<FormLayoutLocation<'a, D>> {
        for (index, node) in nodes.iter().enumerate() {
            if node.id == id {
                return Some(FormLayoutLocation {
                    node,
                    parent,
                    index,
                });
            }
            if let Some(children) = &node.children
                && let Some(found) = find(children, id, Some(&node.id))
            {
                return Some(found);
            }
        }
        None
    }
    find(layout, id, None)
}

/// Every node of the layout in document order, containers before their children
/// (`flattenFormLayout`).
pub fn flatten_form_layout<D>(layout: &[FormLayoutNode<D>]) -> Vec<&FormLayoutNode<D>> {
    fn append<'a, D>(nodes: &'a [FormLayoutNode<D>], out: &mut Vec<&'a FormLayoutNode<D>>) {
        for node in nodes {
            out.push(node);
            if let Some(children) = &node.children {
                append(children, out);
            }
        }
    }
    let mut out = Vec::new();
    append(layout, &mut out);
    out
}

/// Whether the container `parent` (the top level when `None`) takes a node of `kind`.
fn accepts<D>(
    layout: &[FormLayoutNode<D>],
    types: &FormLayoutTypes,
    parent: Option<&str>,
    kind: &str,
) -> bool {
    match parent {
        None => types.root_takes(kind),
        Some(parent) => find_form_layout_node(layout, parent)
            .and_then(|found| types.get(&found.node.kind))
            .is_some_and(|rule| rule.takes(kind)),
    }
}

/// Every rule the layout breaks, in document order (`validateFormLayout`, RC-FORM-LAYOUT-1.2).
pub fn validate_form_layout<D>(
    layout: &[FormLayoutNode<D>],
    types: &FormLayoutTypes,
) -> Vec<FormLayoutIssue> {
    let mut issues = Vec::new();
    let mut seen = BTreeSet::new();
    validate_in_order(layout, Parent::Root, types, &mut seen, &mut issues);
    issues
}

/// The container of nodes being checked: the top level, or a node of a type (`None` when unknown).
#[derive(Clone, Copy)]
enum Parent<'a> {
    Root,
    Container(Option<&'a FormLayoutType>),
}

/// Checks `nodes` and their descendants in document order.
fn validate_in_order<D>(
    nodes: &[FormLayoutNode<D>],
    parent: Parent<'_>,
    types: &FormLayoutTypes,
    seen: &mut BTreeSet<String>,
    issues: &mut Vec<FormLayoutIssue>,
) {
    for node in nodes {
        if !seen.insert(node.id.clone()) {
            issues.push(FormLayoutIssue {
                id: node.id.clone(),
                reason: FormLayoutIssueReason::DuplicateId,
            });
        }
        let rule = types.get(&node.kind);
        match rule {
            None => issues.push(FormLayoutIssue {
                id: node.id.clone(),
                reason: FormLayoutIssueReason::UnknownType,
            }),
            Some(rule) if node.children.is_some() && rule.arrangement.is_none() => {
                issues.push(FormLayoutIssue {
                    id: node.id.clone(),
                    reason: FormLayoutIssueReason::NotContainer,
                });
            }
            Some(_) => {}
        }
        if rule.is_some() {
            let allowed = match parent {
                Parent::Root => types.root_takes(&node.kind),
                Parent::Container(parent) => parent.is_some_and(|parent| parent.takes(&node.kind)),
            };
            if !allowed {
                issues.push(FormLayoutIssue {
                    id: node.id.clone(),
                    reason: FormLayoutIssueReason::Placement,
                });
            }
        }
        if let Some(children) = &node.children {
            validate_in_order(children, Parent::Container(rule), types, seen, issues);
        }
    }
}

/// The children of `parent` (the top level when `None`), to edit.
fn children_mut<'a, D>(
    layout: &'a mut Vec<FormLayoutNode<D>>,
    parent: Option<&str>,
) -> Option<&'a mut Vec<FormLayoutNode<D>>> {
    let Some(parent) = parent else {
        return Some(layout);
    };
    for node in layout.iter_mut() {
        if node.id == parent {
            return Some(node.children.get_or_insert_with(Vec::new));
        }
        if let Some(children) = node.children.as_mut()
            && find_form_layout_node(children, parent).is_some()
        {
            return children_mut(children, Some(parent));
        }
    }
    None
}

/// Removes the node `id` names, with its children, and returns it (`removeFormLayoutNode`).
pub fn remove_form_layout_node<D>(
    layout: &mut Vec<FormLayoutNode<D>>,
    id: &str,
) -> Option<FormLayoutNode<D>> {
    // Walks to the first node in document order, the one every other function finds: a stored
    // layout may repeat an id, at any level (RC-FORM-LAYOUT-1.3).
    let mut at = 0;
    while let Some(node) = layout.get_mut(at) {
        if node.id == id {
            return Some(layout.remove(at));
        }
        if let Some(children) = node.children.as_mut()
            && let Some(removed) = remove_form_layout_node(children, id)
        {
            return Some(removed);
        }
        at += 1;
    }
    None
}

/// Inserts `node` at `place`, its index clamped to the container's children; `false`, leaving the
/// layout as it was, when the container is missing (`insertFormLayoutNode`).
pub fn insert_form_layout_node<D>(
    layout: &mut Vec<FormLayoutNode<D>>,
    node: FormLayoutNode<D>,
    place: &FormLayoutPlace,
) -> bool {
    match children_mut(layout, place.parent.as_deref()) {
        Some(children) => {
            let index = place.index.min(children.len());
            children.insert(index, node);
            true
        }
        None => false,
    }
}

/// The node `id` names, the first in document order.
fn node_mut<'a, D>(
    layout: &'a mut [FormLayoutNode<D>],
    id: &str,
) -> Option<&'a mut FormLayoutNode<D>> {
    for node in layout {
        if node.id == id {
            return Some(node);
        }
        if let Some(children) = node.children.as_mut()
            && let Some(found) = node_mut(children, id)
        {
            return Some(found);
        }
    }
    None
}

/// Changes the node `id` names with `update`; `false` when there is none
/// (`updateFormLayoutNode`).
pub fn update_form_layout_node<D>(
    layout: &mut [FormLayoutNode<D>],
    id: &str,
    update: impl FnOnce(&mut FormLayoutNode<D>),
) -> bool {
    match node_mut(layout, id) {
        Some(node) => {
            update(node);
            true
        }
        None => false,
    }
}

/// Moves the node `id` names to `place`, whose index counts the container's children without the
/// moved node (`moveFormLayoutNode`). A move to a missing container, into the node itself or its
/// descendant leaves the layout as it was and returns `false`.
pub fn move_form_layout_node<D>(
    layout: &mut Vec<FormLayoutNode<D>>,
    id: &str,
    place: &FormLayoutPlace,
) -> bool {
    let Some(found) = find_form_layout_node(layout, id) else {
        return false;
    };
    if let Some(parent) = &place.parent {
        if find_form_layout_node(std::slice::from_ref(found.node), parent).is_some() {
            return false;
        }
        if find_form_layout_node(layout, parent).is_none() {
            return false;
        }
    }
    let Some(node) = remove_form_layout_node(layout, id) else {
        return false;
    };
    insert_form_layout_node(layout, node, place)
}

/// Whether a node of `kind` may go to `place`: the container exists and takes the type, and a
/// moved node (`moved`) is unlocked and not moved into itself (`canPlaceFormLayoutNode`).
pub fn can_place_form_layout_node<D>(
    layout: &[FormLayoutNode<D>],
    types: &FormLayoutTypes,
    kind: &str,
    moved: Option<&str>,
    place: &FormLayoutPlace,
) -> bool {
    if let Some(id) = moved {
        let Some(found) = find_form_layout_node(layout, id) else {
            return false;
        };
        if found.node.locked {
            return false;
        }
        if let Some(parent) = &place.parent
            && find_form_layout_node(std::slice::from_ref(found.node), parent).is_some()
        {
            return false;
        }
    }
    accepts(layout, types, place.parent.as_deref(), kind)
}

/// Every place in document order: each container's slots before, between and after its children
/// (`listFormLayoutPlaces`).
pub fn list_form_layout_places<D>(
    layout: &[FormLayoutNode<D>],
    types: &FormLayoutTypes,
) -> Vec<FormLayoutPlace> {
    fn list<D>(
        nodes: &[FormLayoutNode<D>],
        types: &FormLayoutTypes,
        parent: Option<&str>,
        out: &mut Vec<FormLayoutPlace>,
    ) {
        for (index, node) in nodes.iter().enumerate() {
            out.push(FormLayoutPlace::new(parent, index));
            if types.arrangement_of(node).is_some() {
                list(
                    node.children.as_deref().unwrap_or_default(),
                    types,
                    Some(&node.id),
                    out,
                );
            }
        }
        out.push(FormLayoutPlace::new(parent, nodes.len()));
    }
    let mut out = Vec::new();
    list(layout, types, None, &mut out);
    out
}

/// Which way a keyboard move goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FormLayoutDirection {
    /// Towards the start of the document.
    Previous,
    /// Towards its end.
    Next,
}

/// The next place for the node `id` names in `direction`, in document order, that its type may go
/// to, or `None` at either end: the keyboard's way to move a node into and out of containers
/// (`nextFormLayoutPlace`).
pub fn next_form_layout_place<D: Clone>(
    layout: &[FormLayoutNode<D>],
    types: &FormLayoutTypes,
    id: &str,
    direction: FormLayoutDirection,
) -> Option<FormLayoutPlace> {
    let found = find_form_layout_node(layout, id)?;
    if found.node.locked {
        return None;
    }
    let home = FormLayoutPlace::new(found.parent, found.index);
    let kind = found.node.kind.clone();
    let mut rest = layout.to_vec();
    remove_form_layout_node(&mut rest, id)?;
    let places = list_form_layout_places(&rest, types);
    let at = places.iter().position(|place| *place == home)?;
    let candidates: Box<dyn Iterator<Item = &FormLayoutPlace>> = match direction {
        FormLayoutDirection::Next => Box::new(places.get(at + 1..).unwrap_or_default().iter()),
        FormLayoutDirection::Previous => {
            Box::new(places.get(..at).unwrap_or_default().iter().rev())
        }
    };
    candidates
        .into_iter()
        .find(|place| accepts(&rest, types, place.parent.as_deref(), &kind))
        .cloned()
}
