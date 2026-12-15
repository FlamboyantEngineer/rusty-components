//! JSON values from a schema compared with a tree and written as text (ui-components
//! `json-value.ts`). Equality walks an explicit stack.

use serde_json::Value;

use super::{
    decimal::read_decimal,
    tree::{Content, Node, Scalar},
};

/// Whether `node` holds `value`: numbers compare by their decimal spelling, arrays in order and
/// objects by their own keys whatever their order, a repeated key taking its last value.
pub(crate) fn is_equal(node: &Node, value: &Value) -> bool {
    let mut pending = vec![(node, value)];
    while let Some((node, value)) = pending.pop() {
        let equal = match (&node.content, value) {
            (Content::Scalar(Scalar::Null), Value::Null) => true,
            (Content::Scalar(Scalar::Bool(a)), Value::Bool(b)) => a == b,
            (Content::Scalar(Scalar::String(a)), Value::String(b)) => a == b,
            (Content::Scalar(Scalar::Number(a)), Value::Number(b)) => {
                *a == read_decimal(&b.to_string())
            }
            (Content::Array(items), Value::Array(values)) => {
                pending.extend(items.iter().zip(values));
                items.len() == values.len()
            }
            (Content::Object(_), Value::Object(values)) => {
                let members = node.members();
                let same_keys = members.len() == values.len();
                for member in members {
                    match values.get(&member.key) {
                        Some(value) => pending.push((&member.value, value)),
                        None => return false,
                    }
                }
                same_keys
            }
            _ => false,
        };
        if !equal {
            return false;
        }
    }
    true
}

/// A value as compact JSON text.
pub(crate) fn to_text(value: &Value) -> String {
    serde_json::to_string(value).unwrap_or_else(|_| "null".to_owned())
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::json::tree::parse_tree;

    // RC-CODE-EDITOR-13.1
    #[test]
    fn values_compare_by_value() {
        let equal =
            |text: &str, value: &Value| parse_tree(text).is_some_and(|node| is_equal(&node, value));
        assert!(equal(
            r#"{"b": [1, 2.50], "a": null}"#,
            &json!({"a": null, "b": [1, 2.5]})
        ));
        assert!(equal(r#"{"a": 1, "a": 2}"#, &json!({"a": 2})));
        assert!(!equal("[2, 1]", &json!([1, 2])));
        assert!(!equal(r#"{"a": 1}"#, &json!({"a": 1, "b": 2})));
        assert!(equal("1e2", &json!(100)));
        assert!(!equal("\"1\"", &json!(1)));
        assert_eq!(to_text(&json!({"a": [true, "x"]})), r#"{"a":[true,"x"]}"#);
    }
}
