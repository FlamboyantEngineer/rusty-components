//! The subset of JSON Schema a code field checks, completes and documents (ui-components
//! `json-schema.ts`, RC-CODE-EDITOR-13.1): types, enumerations, constants, object properties,
//! array items and the number, string and array limits. Checking walks an explicit stack.

use std::hash::{DefaultHasher, Hash as _, Hasher as _};

use regex_automata::meta::Regex;
use serde_json::Value;

use super::{
    decimal::compare_to_bound,
    tree::{Content, Node, Scalar, Step},
    value::{is_equal, to_text},
};
use crate::common::sort::OrderOnce as _;
use crate::strings;

/// A JSON Schema `type`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum JsonSchemaType {
    /// `object`.
    Object,
    /// `array`.
    Array,
    /// `string`.
    String,
    /// `number`.
    Number,
    /// `integer`: a number without a fraction.
    Integer,
    /// `boolean`.
    Boolean,
    /// `null`.
    Null,
}

impl JsonSchemaType {
    /// The type's name in JSON Schema.
    pub fn name(self) -> &'static str {
        match self {
            Self::Object => "object",
            Self::Array => "array",
            Self::String => "string",
            Self::Number => "number",
            Self::Integer => "integer",
            Self::Boolean => "boolean",
            Self::Null => "null",
        }
    }
}

/// What `additionalProperties` says of keys `properties` does not name.
#[derive(Clone, Debug, Default)]
enum Additional {
    #[default]
    Any,
    Refused,
    Schema(Box<JsonSchema>),
}

/// A JSON Schema, in the subset the code field understands (`schema`). Build it with the
/// keyword methods; keywords outside the subset have no method.
#[derive(Clone, Debug, Default)]
pub struct JsonSchema {
    types: Vec<JsonSchemaType>,
    enumeration: Option<Vec<Value>>,
    constant: Option<Value>,
    properties: Vec<(String, JsonSchema)>,
    required: Vec<String>,
    additional: Additional,
    items: Option<Box<JsonSchema>>,
    minimum: Option<f64>,
    maximum: Option<f64>,
    min_length: Option<usize>,
    max_length: Option<usize>,
    /// The pattern as written and compiled.
    pattern: Option<(String, Regex)>,
    min_items: Option<usize>,
    max_items: Option<usize>,
    description: Option<String>,
    default: Option<Value>,
}

impl JsonSchema {
    /// A schema any value meets until keywords narrow it.
    pub fn new() -> Self {
        Self::default()
    }

    /// A schema of one `type`.
    pub fn of_type(kind: JsonSchemaType) -> Self {
        Self::new().types([kind])
    }

    /// `type: "object"`.
    pub fn object() -> Self {
        Self::of_type(JsonSchemaType::Object)
    }

    /// `type: "array"`.
    pub fn array() -> Self {
        Self::of_type(JsonSchemaType::Array)
    }

    /// `type: "string"`.
    pub fn string() -> Self {
        Self::of_type(JsonSchemaType::String)
    }

    /// `type: "number"`.
    pub fn number() -> Self {
        Self::of_type(JsonSchemaType::Number)
    }

    /// `type: "integer"`.
    pub fn integer() -> Self {
        Self::of_type(JsonSchemaType::Integer)
    }

    /// `type: "boolean"`.
    pub fn boolean() -> Self {
        Self::of_type(JsonSchemaType::Boolean)
    }

    /// `type: "null"`.
    pub fn null() -> Self {
        Self::of_type(JsonSchemaType::Null)
    }

    /// `type` as a list: a value of any of them.
    #[must_use]
    pub fn types(mut self, types: impl IntoIterator<Item = JsonSchemaType>) -> Self {
        self.types = types.into_iter().collect();
        self
    }

    /// `enum`: the allowed values.
    #[must_use]
    pub fn enumeration<V: Into<Value>>(mut self, values: impl IntoIterator<Item = V>) -> Self {
        self.enumeration = Some(values.into_iter().map(Into::into).collect());
        self
    }

    /// `const`: the one allowed value.
    #[must_use]
    pub fn constant(mut self, value: impl Into<Value>) -> Self {
        self.constant = Some(value.into());
        self
    }

    /// One entry of `properties`: the schema of key `name`. Completions list the properties in
    /// the order they are added.
    #[must_use]
    pub fn property(mut self, name: impl Into<String>, schema: JsonSchema) -> Self {
        let name = name.into();
        self.properties.retain(|(other, _)| *other != name);
        self.properties.push((name, schema));
        self
    }

    /// `required`: properties an object must have.
    #[must_use]
    pub fn required<S: Into<String>>(mut self, names: impl IntoIterator<Item = S>) -> Self {
        self.required = names.into_iter().map(Into::into).collect();
        self
    }

    /// `additionalProperties: false` refuses keys `properties` does not name (`true`, the
    /// default, allows them).
    #[must_use]
    pub fn additional_properties(mut self, allowed: bool) -> Self {
        self.additional = if allowed {
            Additional::Any
        } else {
            Additional::Refused
        };
        self
    }

    /// `additionalProperties` as a schema, for every key `properties` does not name.
    #[must_use]
    pub fn additional_schema(mut self, schema: JsonSchema) -> Self {
        self.additional = Additional::Schema(Box::new(schema));
        self
    }

    /// `items`: the schema of every array item.
    #[must_use]
    pub fn items(mut self, schema: JsonSchema) -> Self {
        self.items = Some(Box::new(schema));
        self
    }

    /// `minimum`, compared by its decimal spelling.
    #[must_use]
    pub fn minimum(mut self, minimum: f64) -> Self {
        self.minimum = Some(minimum);
        self
    }

    /// `maximum`, compared by its decimal spelling.
    #[must_use]
    pub fn maximum(mut self, maximum: f64) -> Self {
        self.maximum = Some(maximum);
        self
    }

    /// `minLength`, in characters.
    #[must_use]
    pub fn min_length(mut self, length: usize) -> Self {
        self.min_length = Some(length);
        self
    }

    /// `maxLength`, in characters.
    #[must_use]
    pub fn max_length(mut self, length: usize) -> Self {
        self.max_length = Some(length);
        self
    }

    /// `pattern`: a regular expression a string must match somewhere. A pattern that is not a
    /// valid expression is ignored.
    #[must_use]
    pub fn pattern(mut self, pattern: &str) -> Self {
        self.pattern = Regex::new(pattern)
            .ok()
            .map(|compiled| (pattern.to_owned(), compiled));
        self
    }

    /// `minItems`.
    #[must_use]
    pub fn min_items(mut self, count: usize) -> Self {
        self.min_items = Some(count);
        self
    }

    /// `maxItems`.
    #[must_use]
    pub fn max_items(mut self, count: usize) -> Self {
        self.max_items = Some(count);
        self
    }

    /// `description`: documentation in completions and hover tips.
    #[must_use]
    pub fn description(mut self, description: impl Into<String>) -> Self {
        self.description = Some(description.into());
        self
    }

    /// `default`: offered as a value completion and as a new key's starting value.
    #[must_use]
    pub fn default_value(mut self, value: impl Into<Value>) -> Self {
        self.default = Some(value.into());
        self
    }

    /// A hash of everything that decides what the schema checks: a host may build it again every
    /// frame, so its address says nothing.
    pub(crate) fn fingerprint(&self) -> u64 {
        let mut hasher = DefaultHasher::new();
        let mut waiting = vec![self];
        while let Some(schema) = waiting.pop() {
            (
                &schema.types,
                &schema.enumeration,
                &schema.constant,
                &schema.required,
                std::mem::discriminant(&schema.additional),
                schema.items.is_some(),
                [schema.minimum, schema.maximum].map(|bound| bound.map(f64::to_bits)),
                [
                    schema.min_length,
                    schema.max_length,
                    schema.min_items,
                    schema.max_items,
                ],
                schema.pattern.as_ref().map(|(written, _)| written),
                schema.properties.len(),
            )
                .hash(&mut hasher);
            for (name, property) in &schema.properties {
                name.hash(&mut hasher);
                waiting.push(property);
            }
            if let Additional::Schema(extra) = &schema.additional {
                waiting.push(extra);
            }
            waiting.extend(schema.items.as_deref());
        }
        hasher.finish()
    }

    pub(crate) fn type_list(&self) -> &[JsonSchemaType] {
        &self.types
    }

    pub(crate) fn properties(&self) -> &[(String, JsonSchema)] {
        &self.properties
    }

    pub(crate) fn about(&self) -> Option<&str> {
        self.description.as_deref()
    }

    pub(crate) fn starting_value(&self) -> Option<&Value> {
        self.default.as_ref()
    }

    /// The values the schema lists: its `const`, else its `enum`.
    pub(crate) fn listed(&self) -> Option<Vec<&Value>> {
        match (&self.constant, &self.enumeration) {
            (Some(constant), _) => Some(vec![constant]),
            (None, Some(values)) => Some(values.iter().collect()),
            (None, None) => None,
        }
    }

    /// The schema of key `name`: only its own `properties` name keys.
    fn own_property(&self, name: &str) -> Option<&JsonSchema> {
        self.properties
            .iter()
            .find(|(other, _)| other == name)
            .map(|(_, schema)| schema)
    }
}

/// A value that breaks the schema, and the bytes to mark.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct SchemaIssue {
    pub message: String,
    pub start: usize,
    pub end: usize,
}

fn has_type(node: &Node, kind: JsonSchemaType) -> bool {
    match (&node.content, kind) {
        (Content::Object(_), JsonSchemaType::Object)
        | (Content::Array(_), JsonSchemaType::Array)
        | (Content::Scalar(Scalar::String(_)), JsonSchemaType::String)
        | (Content::Scalar(Scalar::Number(_)), JsonSchemaType::Number)
        | (Content::Scalar(Scalar::Bool(_)), JsonSchemaType::Boolean)
        | (Content::Scalar(Scalar::Null), JsonSchemaType::Null) => true,
        (Content::Scalar(Scalar::Number(number)), JsonSchemaType::Integer) => number.is_integer(),
        _ => false,
    }
}

/// The type and the listed values; answers whether to check further.
fn check_value(node: &Node, schema: &JsonSchema, issues: &mut Vec<SchemaIssue>) -> bool {
    let mut report = |message: String| {
        issues.push(SchemaIssue {
            message,
            start: node.start,
            end: node.end,
        });
    };
    if !schema.types.is_empty() && !schema.types.iter().any(|kind| has_type(node, *kind)) {
        let names: Vec<&str> = schema.types.iter().map(|kind| kind.name()).collect();
        report(strings::json_type_mismatch(&names));
        return false;
    }
    let constant = schema.constant.as_ref().map(std::slice::from_ref);
    for allowed in [schema.enumeration.as_deref(), constant]
        .into_iter()
        .flatten()
    {
        if !allowed.iter().any(|value| is_equal(node, value)) {
            let texts: Vec<String> = allowed.iter().map(to_text).collect();
            let texts: Vec<&str> = texts.iter().map(String::as_str).collect();
            report(strings::json_value_mismatch(&texts));
            return false;
        }
    }
    true
}

fn check_scalar(node: &Node, scalar: &Scalar, schema: &JsonSchema, issues: &mut Vec<SchemaIssue>) {
    let mut report = |message: String| {
        issues.push(SchemaIssue {
            message,
            start: node.start,
            end: node.end,
        });
    };
    match scalar {
        Scalar::Number(number) => {
            if let Some(minimum) = schema.minimum
                && compare_to_bound(number, minimum).is_lt()
            {
                report(strings::range_underflow(&format!("{minimum}")));
            }
            if let Some(maximum) = schema.maximum
                && compare_to_bound(number, maximum).is_gt()
            {
                report(strings::range_overflow(&format!("{maximum}")));
            }
        }
        Scalar::String(text) => {
            let length = text.chars().count();
            if let Some(min) = schema.min_length
                && length < min
            {
                report(strings::too_short(min));
            }
            if let Some(max) = schema.max_length
                && length > max
            {
                report(strings::too_long(max));
            }
            if let Some((_, pattern)) = &schema.pattern
                && !pattern.is_match(text)
            {
                report(strings::PATTERN_MISMATCH.to_owned());
            }
        }
        Scalar::Bool(_) | Scalar::Null => {}
    }
}

/// The most problems found: far more than a reader steps through.
pub(crate) const MAX_ISSUES: usize = 1000;

/// The places a tree breaks `schema`, in document order, the first [`MAX_ISSUES`] of them.
pub(crate) fn validate(node: &Node, schema: &JsonSchema) -> Vec<SchemaIssue> {
    let mut issues = Vec::new();
    let mut new_issues = Vec::new();
    let mut pending = vec![(node, schema)];
    while issues.len() < MAX_ISSUES
        && let Some((node, schema)) = pending.pop()
    {
        if !check_value(node, schema, &mut issues) {
            continue;
        }
        let mut report = |message: String, start: usize, end: usize| {
            new_issues.push(SchemaIssue {
                message,
                start,
                end,
            });
        };
        match &node.content {
            Content::Scalar(scalar) => check_scalar(node, scalar, schema, &mut new_issues),
            Content::Array(items) => {
                if let Some(min) = schema.min_items
                    && items.len() < min
                {
                    report(strings::json_too_few_items(min), node.start, node.end);
                }
                if let Some(max) = schema.max_items
                    && items.len() > max
                {
                    report(strings::json_too_many_items(max), node.start, node.end);
                }
                if let Some(item) = &schema.items {
                    pending.extend(items.iter().rev().map(|node| (node, &**item)));
                }
            }
            Content::Object(_) => {
                let members = node.members();
                for name in &schema.required {
                    if !members.iter().any(|member| member.key == *name) {
                        report(
                            strings::json_missing_property(name),
                            node.start,
                            node.start + 1,
                        );
                    }
                }
                for member in members.iter().rev() {
                    match (schema.own_property(&member.key), &schema.additional) {
                        (Some(own), _) => pending.push((&member.value, own)),
                        (None, Additional::Refused) => report(
                            strings::json_unknown_property(&member.key),
                            member.start,
                            member.end,
                        ),
                        (None, Additional::Schema(extra)) => pending.push((&member.value, extra)),
                        (None, Additional::Any) => {}
                    }
                }
            }
        }
        issues.append(&mut new_issues);
    }
    issues.order_by_key(|issue| issue.start);
    issues.truncate(MAX_ISSUES);
    issues
}

/// The schema of the value at `path`, through `properties`, `additionalProperties` and `items`.
pub(crate) fn find_subschema<'s>(schema: &'s JsonSchema, path: &[Step]) -> Option<&'s JsonSchema> {
    let mut current = schema;
    for step in path {
        current = match step {
            Step::Index(_) => current.items.as_deref()?,
            Step::Key(name) => match (current.own_property(name), &current.additional) {
                (Some(own), _) => own,
                (None, Additional::Schema(extra)) => extra,
                (None, _) => return None,
            },
        };
    }
    Some(current)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::json::tree::parse_tree;

    fn problems(source: &str, schema: &JsonSchema) -> Vec<(String, String)> {
        parse_tree(source)
            .map(|tree| validate(&tree, schema))
            .unwrap_or_default()
            .into_iter()
            .map(|issue| {
                (
                    source
                        .get(issue.start..issue.end)
                        .unwrap_or_default()
                        .to_owned(),
                    issue.message,
                )
            })
            .collect()
    }

    fn pair(text: &str, message: &str) -> (String, String) {
        (text.to_owned(), message.to_owned())
    }

    // RC-CODE-EDITOR-13.1
    #[test]
    fn the_schema_subset_marks_each_value() {
        let schema = JsonSchema::object()
            .property(
                "name",
                JsonSchema::string().min_length(2).pattern("^[a-z]+$"),
            )
            .property("beds", JsonSchema::integer().minimum(1.0).maximum(20.0))
            .property("soil", JsonSchema::new().enumeration(["loam", "clay"]))
            .property("kind", JsonSchema::new().constant(json!({"a": [1, 2]})))
            .property(
                "tags",
                JsonSchema::array().max_items(1).items(JsonSchema::string()),
            )
            .required(["name", "id"])
            .additional_properties(false);
        let source = r#"{"name": "A", "beds": 2.5, "soil": "sand", "kind": {"a": [1, 2.0]}, "tags": [1, "x"], "constructor": 1}"#;
        assert_eq!(
            problems(source, &schema),
            [
                pair("{", "Missing property \"id\"."),
                pair("\"A\"", "Use at least 2 characters."),
                pair("\"A\"", "Enter a value in the expected format."),
                pair("2.5", "Expected integer."),
                pair("\"sand\"", "Expected one of \"loam\" or \"clay\"."),
                pair("[1, \"x\"]", "Use 1 item or fewer."),
                pair("1", "Expected string."),
                pair(
                    "\"constructor\"",
                    "Property \"constructor\" is not allowed."
                ),
            ]
        );
        assert_eq!(
            problems(
                "[30, 1e1, -1]",
                &JsonSchema::array().items(JsonSchema::number().maximum(10.0).minimum(0.0))
            ),
            [
                pair("30", "Enter 10 or less."),
                pair("-1", "Enter 0 or more.")
            ]
        );
        assert_eq!(
            problems(
                "\"x\"",
                &JsonSchema::new().types([JsonSchemaType::Number, JsonSchemaType::Null])
            ),
            [pair("\"x\"", "Expected number or null.")]
        );
        let extra = JsonSchema::object().additional_schema(JsonSchema::boolean());
        assert_eq!(
            problems(r#"{"a": 1}"#, &extra),
            [pair("1", "Expected boolean.")]
        );
        assert_eq!(
            problems("\"x\"", &JsonSchema::string().pattern("(")),
            Vec::<(String, String)>::new()
        );
    }

    // RC-CODE-EDITOR-13.1: a list wrong throughout reports its first 1,000 problems.
    #[test]
    fn problems_are_counted_up_to_a_limit() {
        let source = format!("[{}1]", "1,".repeat(5000));
        let schema = JsonSchema::array().items(JsonSchema::string());
        assert_eq!(problems(&source, &schema).len(), MAX_ISSUES);
        assert_eq!(
            schema.fingerprint(),
            JsonSchema::array()
                .items(JsonSchema::string())
                .fingerprint()
        );
        assert_ne!(
            schema.fingerprint(),
            JsonSchema::array()
                .items(JsonSchema::string().max_length(3))
                .fingerprint()
        );
    }

    // RC-CODE-EDITOR-13.2
    #[test]
    fn paths_find_their_schema() {
        let schema = JsonSchema::object()
            .property(
                "rows",
                JsonSchema::array().items(JsonSchema::string().description("Row")),
            )
            .additional_schema(JsonSchema::number().description("Other"));
        let about = |path: &[Step]| find_subschema(&schema, path).and_then(JsonSchema::about);
        assert_eq!(
            about(&[Step::Key("rows".into()), Step::Index(3)]),
            Some("Row")
        );
        assert_eq!(about(&[Step::Key("zz".into())]), Some("Other"));
        assert_eq!(about(&[Step::Key("zz".into()), Step::Index(0)]), None);
    }
}
