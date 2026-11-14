//! A check of a JSON value against the report's JSON Schema, shared by the tests of the report
//! crate and of the command.
//!
//! No JSON Schema validator meets the project's dependency rules today, so `check` covers the
//! keywords the generated schema uses; see
//! `docs/adr/0060-json-report-is-a-versioned-contract-with-a-generated-schema.md`.

use serde_json::Value;

/// Checks `value` against `schema` for the keywords the generated schema uses, and fails on any
/// keyword it does not know, so a new keyword can't pass unchecked. It is stricter than the
/// schema in one way: an object key that neither the schema nor a schema it refers to names is
/// an error, because the report itself must not write keys its schema does not describe.
pub fn check(root: &Value, schema: &Value, value: &Value, path: &str, errors: &mut Vec<String>) {
    check_keywords(root, schema, value, path, errors);
    if let Some(object) = value.as_object() {
        let mut named = Vec::new();
        named_keys(root, schema, &mut named);
        if !named.is_empty() {
            for key in object.keys().filter(|key| !named.contains(key)) {
                errors.push(format!("{path}: has a key the schema does not name: {key}"));
            }
        }
    }
    errors.sort();
}

/// The keys that `schema` and the schemas it refers to describe.
fn named_keys(root: &Value, schema: &Value, named: &mut Vec<String>) {
    if let Some(properties) = schema.get("properties").and_then(Value::as_object) {
        named.extend(properties.keys().cloned());
    }
    if let Some(reference) = schema.get("$ref").and_then(Value::as_str) {
        named_keys(root, resolve(root, reference), named);
    }
}

fn resolve<'root>(root: &'root Value, reference: &str) -> &'root Value {
    let pointer = reference.strip_prefix('#').expect("a local reference");
    root.pointer(pointer).expect("the reference resolves")
}

fn check_keywords(
    root: &Value,
    schema: &Value,
    value: &Value,
    path: &str,
    errors: &mut Vec<String>,
) {
    let schema = schema.as_object().expect("a schema is an object");
    for (keyword, argument) in schema {
        match keyword.as_str() {
            "$schema" | "title" | "description" | "format" | "$defs" => {}
            "$ref" => {
                let target = resolve(root, argument.as_str().expect("a reference"));
                check_keywords(root, target, value, path, errors);
            }
            "type" => {
                let types: Vec<&str> = match argument {
                    Value::Array(names) => names.iter().filter_map(Value::as_str).collect(),
                    other => vec![other.as_str().expect("a type name")],
                };
                if !types.iter().any(|name| has_type(value, name)) {
                    errors.push(format!("{path}: is not of type {types:?}"));
                }
            }
            "const" => {
                if value != argument {
                    errors.push(format!("{path}: is not the constant"));
                }
            }
            "enum" => {
                let allowed = argument.as_array().expect("enum is a list");
                if !allowed.contains(value) {
                    errors.push(format!("{path}: is not one of the allowed values"));
                }
            }
            "minimum" => {
                let minimum = argument.as_f64().expect("a number");
                if value.as_f64().is_some_and(|number| number < minimum) {
                    errors.push(format!("{path}: is below the minimum"));
                }
            }
            "pattern" => check_digest_pattern(argument, value, path, errors),
            "required" => check_required(argument, value, path, errors),
            "properties" => check_properties(root, argument, value, path, errors),
            "items" => {
                for (index, item) in value.as_array().into_iter().flatten().enumerate() {
                    check(root, argument, item, &format!("{path}/{index}"), errors);
                }
            }
            "anyOf" => {
                let alternatives = argument.as_array().expect("anyOf is a list");
                let matches_one = alternatives.iter().any(|alternative| {
                    let mut inner = Vec::new();
                    check(root, alternative, value, path, &mut inner);
                    inner.is_empty()
                });
                if !matches_one {
                    errors.push(format!("{path}: matches none of the alternatives"));
                }
            }
            "oneOf" => {
                let alternatives = argument.as_array().expect("oneOf is a list");
                let matching = alternatives
                    .iter()
                    .filter(|alternative| {
                        let mut inner = Vec::new();
                        check(root, alternative, value, path, &mut inner);
                        inner.is_empty()
                    })
                    .count();
                if matching != 1 {
                    errors.push(format!(
                        "{path}: matches {matching} of the alternatives, not exactly 1"
                    ));
                }
            }
            other => panic!("the schema check does not know the keyword {other}"),
        }
    }
}

fn check_digest_pattern(argument: &Value, value: &Value, path: &str, errors: &mut Vec<String>) {
    // The digest's is the only pattern in the schema. Another one must fail here until this
    // check learns it.
    assert_eq!(argument, "^[0-9a-f]{64}$", "unknown pattern");
    let matches = value.as_str().is_some_and(|text| {
        text.len() == 64
            && text
                .bytes()
                .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
    });
    if !matches {
        errors.push(format!("{path}: does not match the digest pattern"));
    }
}

fn check_required(argument: &Value, value: &Value, path: &str, errors: &mut Vec<String>) {
    let Some(object) = value.as_object() else {
        return;
    };
    for key in argument.as_array().expect("required is a list") {
        let key = key.as_str().expect("a key");
        if !object.contains_key(key) {
            errors.push(format!("{path}: lacks the key {key}"));
        }
    }
}

fn check_properties(
    root: &Value,
    properties: &Value,
    value: &Value,
    path: &str,
    errors: &mut Vec<String>,
) {
    let (Some(properties), Some(object)) = (properties.as_object(), value.as_object()) else {
        return;
    };
    for (key, item) in object {
        if let Some(property) = properties.get(key) {
            check(root, property, item, &format!("{path}/{key}"), errors);
        }
    }
}

fn has_type(value: &Value, name: &str) -> bool {
    match name {
        "object" => value.is_object(),
        "array" => value.is_array(),
        "string" => value.is_string(),
        "boolean" => value.is_boolean(),
        "null" => value.is_null(),
        "number" => value.is_number(),
        "integer" => value.is_i64() || value.is_u64(),
        other => panic!("unknown type {other}"),
    }
}
