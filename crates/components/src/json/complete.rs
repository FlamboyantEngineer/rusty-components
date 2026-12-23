//! Completions and hover documentation for JSON text from its schema (ui-components
//! `json-complete.ts`, RC-CODE-EDITOR-13.2 to 13.5): the keys an object may still take, the
//! values a schema lists, and each key's or value's description.

use serde_json::Value;

use super::{
    schema::{JsonSchema, JsonSchemaType, find_subschema},
    tree::{CaretContext, Step, find_context, unquote},
    value::to_text,
};
use crate::{Completion, CompletionAnswer, CompletionRequest};

/// Quotes `\`, `$` and `}` so a snippet inserts them as written.
fn escape_snippet(text: &str) -> String {
    let mut escaped = String::with_capacity(text.len());
    for c in text.chars() {
        if matches!(c, '\\' | '$' | '}') {
            escaped.push('\\');
        }
        escaped.push(c);
    }
    escaped
}

/// What a new key's value starts as: a snippet field holding the schema's first listed value or
/// its default, else an empty value of its first type.
fn template_of(schema: &JsonSchema) -> String {
    let first: Option<&Value> = schema
        .listed()
        .and_then(|values| values.first().copied())
        .or(schema.starting_value());
    if let Some(value) = first {
        return format!("${{{}}}", escape_snippet(&to_text(value)));
    }
    match schema.type_list().first() {
        Some(JsonSchemaType::String) => "\"${}\"",
        Some(JsonSchemaType::Number | JsonSchemaType::Integer) => "${0}",
        Some(JsonSchemaType::Boolean) => "${false}",
        Some(JsonSchemaType::Null) => "null",
        Some(JsonSchemaType::Object) => "{${}}",
        Some(JsonSchemaType::Array) => "[${}]",
        None => "${}",
    }
    .to_owned()
}

fn key_options(
    schema: &JsonSchema,
    context: &CaretContext,
    typing: Option<&str>,
    has_colon: bool,
) -> Vec<Completion> {
    schema
        .properties()
        .iter()
        .filter(|(name, _)| typing == Some(name.as_str()) || !context.keys.contains(name))
        .map(|(name, property)| {
            let key = escape_snippet(&to_text(&Value::String(name.clone())));
            let types: Vec<&str> = property
                .type_list()
                .iter()
                .map(|kind| kind.name())
                .collect();
            let mut option = Completion::new(to_text(&Value::String(name.clone())))
                .kind("property")
                .insert_text(if has_colon {
                    key
                } else {
                    format!("{key}: {}", template_of(property))
                });
            if !types.is_empty() {
                option = option.description(types.join(" | "));
            }
            if let Some(about) = property.about() {
                option = option.documentation(about);
            }
            option
        })
        .collect()
}

fn value_options(schema: &JsonSchema) -> Vec<Completion> {
    let types = schema.type_list();
    let mut values: Vec<Value> = Vec::new();
    if let Some(listed) = schema.listed() {
        values.extend(listed.into_iter().cloned());
    } else {
        if types.contains(&JsonSchemaType::Boolean) {
            values.extend([Value::Bool(true), Value::Bool(false)]);
        }
        if types.contains(&JsonSchemaType::Null) {
            values.push(Value::Null);
        }
        values.extend(schema.starting_value().cloned());
    }
    let mut labels: Vec<String> = Vec::new();
    for value in &values {
        let label = to_text(value);
        if !labels.contains(&label) {
            labels.push(label);
        }
    }
    labels
        .into_iter()
        .map(|label| {
            let option = Completion::new(label).kind("value");
            match schema.about() {
                Some(about) => option.documentation(about),
                None => option,
            }
        })
        .collect()
}

/// The schema's completions at the request's caret (RC-CODE-EDITOR-13.4): while a key or value is
/// typed, after a colon and on Ctrl+Space, never after a complete root value. They replace the
/// key or value typed so far, never past the caret's line.
pub(crate) fn complete(
    schema: &JsonSchema,
    request: &CompletionRequest<'_>,
) -> Option<CompletionAnswer> {
    let value = request.value;
    let caret = request.caret;
    let context = find_context(value, caret)?;
    let after_colon = !context.at_key
        && value
            .get(..caret)
            .unwrap_or_default()
            .trim_end()
            .ends_with(':');
    if !(request.explicit || context.token.is_some() || after_colon) {
        return None;
    }
    let target = find_subschema(schema, &context.path)?;
    let token = context.token;
    let from = token.map_or(caret, |token| token.start);
    let line_end = value
        .get(caret..)
        .unwrap_or_default()
        .find(['\n', '\r'])
        .map_or(value.len(), |at| caret + at);
    let to = token.map_or(caret, |token| token.end).min(line_end);
    let options = if context.at_key {
        let typing =
            token.map(|token| unquote(value.get(token.start..token.end).unwrap_or_default()));
        let has_colon = value
            .get(to..)
            .unwrap_or_default()
            .trim_start()
            .starts_with(':');
        key_options(target, &context, typing.as_deref(), has_colon)
    } else {
        value_options(target)
    };
    Some(CompletionAnswer::new(options).from(from).to(to))
}

/// The description of the key or value at byte `offset` (RC-CODE-EDITOR-13.5); `None` without
/// one.
pub(crate) fn describe_at(schema: &JsonSchema, source: &str, offset: usize) -> Option<String> {
    let context = find_context(source, offset + 1)?;
    let token = context.token?;
    if offset < token.start {
        return None;
    }
    let mut path = context.path;
    if context.at_key {
        path.push(Step::Key(unquote(
            source.get(token.start..token.end).unwrap_or_default(),
        )));
    }
    find_subschema(schema, &path)?.about().map(str::to_owned)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn schema() -> JsonSchema {
        JsonSchema::object()
            .property(
                "name",
                JsonSchema::string().description("What it is called"),
            )
            .property(
                "soil",
                JsonSchema::string()
                    .enumeration(["loam", "clay"])
                    .description("Bed soil"),
            )
            .property("open", JsonSchema::boolean())
            .property("note", JsonSchema::new().default_value("a $b}"))
    }

    /// Where the options go and what each shows and inserts.
    type Answer = (usize, usize, Vec<(String, String)>);

    fn answer(source: &str, caret: usize, explicit: bool) -> Option<Answer> {
        let request = CompletionRequest {
            value: source,
            caret,
            query: "",
            explicit,
        };
        complete(&schema(), &request).map(|answer| {
            let options = answer
                .options
                .iter()
                .map(|option| (option.label.clone(), option.inserted().to_owned()))
                .collect();
            (
                answer.from.unwrap_or(caret),
                answer.to.unwrap_or(caret),
                options,
            )
        })
    }

    fn pair(label: &str, inserted: &str) -> (String, String) {
        (label.to_owned(), inserted.to_owned())
    }

    // RC-CODE-EDITOR-13.2, 13.4
    #[test]
    fn keys_complete_with_a_starting_value() {
        let source = "{\"name\": \"x\", \"so";
        assert_eq!(
            answer(source, source.len(), false),
            Some((
                14,
                source.len(),
                vec![
                    pair("\"soil\"", "\"soil\": ${\"loam\"}"),
                    pair("\"open\"", "\"open\": ${false}"),
                    pair("\"note\"", "\"note\": ${\"a \\$b\\}\"}"),
                ]
            ))
        );
        // A key already followed by a colon is replaced alone; nothing past the caret's line.
        let source = "{\"so\": 1}";
        let replaced = answer(source, 3, false);
        assert_eq!(
            replaced.as_ref().map(|(from, to, _)| (*from, *to)),
            Some((1, 5))
        );
        assert!(
            replaced.is_some_and(|(_, _, options)| options.contains(&pair("\"soil\"", "\"soil\"")))
        );
        let open = "{\"so\n}";
        assert_eq!(answer(open, 3, false).map(|(_, to, _)| to), Some(4));
        // Not between keys unless asked, never after the root value.
        assert_eq!(answer("{ }", 2, false), None);
        assert!(answer("{ }", 2, true).is_some());
        assert_eq!(answer("{} ", 3, true), None);
    }

    // RC-CODE-EDITOR-13.3
    #[test]
    fn values_complete_from_the_schema() {
        let source = "{\"soil\": ";
        assert_eq!(
            answer(source, source.len(), false).map(|(_, _, options)| options),
            Some(vec![
                pair("\"loam\"", "\"loam\""),
                pair("\"clay\"", "\"clay\"")
            ])
        );
        let source = "{\"open\": false";
        assert_eq!(
            answer(source, source.len(), false),
            Some((9, 14, vec![pair("true", "true"), pair("false", "false")]))
        );
    }

    // RC-CODE-EDITOR-13.5
    #[test]
    fn hover_reads_the_description() {
        let source = "{\"n\\u0061me\": \"x\", \"soil\": \"clay\"}";
        assert_eq!(
            describe_at(&schema(), source, 3).as_deref(),
            Some("What it is called")
        );
        let clay = source.find("\"clay").unwrap_or(0);
        assert_eq!(
            describe_at(&schema(), source, clay + 2).as_deref(),
            Some("Bed soil")
        );
        assert_eq!(describe_at(&schema(), source, 0), None);
    }
}
