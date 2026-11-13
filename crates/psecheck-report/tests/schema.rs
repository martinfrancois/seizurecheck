//! The published JSON Schema: it must match the report's types, and reports must be valid
//! against it.
//!
//! No JSON Schema validator meets the project's dependency rules today, so `check` below
//! covers the keywords the generated schema uses; see
//! `docs/adr/0060-json-report-is-a-versioned-contract-with-a-generated-schema.md`.

#[expect(
    dead_code,
    reason = "the shared fixtures also serve tests in other files"
)]
mod support;

use std::path::PathBuf;

use serde_json::Value;

use psecheck_report::{Report, ViewingCondition};
use support::{default_viewing_condition, input, iso, itu, nhk, video, wcag};

/// Set this variable to rewrite the checked-in schema from the types.
const WRITE_VARIABLE: &str = "PSECHECK_WRITE_SCHEMA";

fn schema_path() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("schema/report.schema.json")
}

#[test]
fn checked_in_schema_matches_the_types() {
    let generated = psecheck_report::json_schema();
    let path = schema_path();
    if std::env::var_os(WRITE_VARIABLE).is_some() {
        std::fs::write(&path, &generated).expect("the schema file is writable");
    }
    let checked_in = std::fs::read_to_string(&path).unwrap_or_default();

    assert!(
        checked_in == generated,
        "{} differs from the schema the types generate. If the change to the report is \
         intended, raise the schema version as docs/adr say, then run \
         `{WRITE_VARIABLE}=1 cargo test -p psecheck-report --test schema` and commit the file.",
        path.display()
    );
}

#[test]
fn schema_version_in_the_schema_is_the_one_reports_carry() {
    let schema: serde_json::Value =
        serde_json::from_str(&psecheck_report::json_schema()).expect("the schema is JSON");

    assert_eq!(
        schema["properties"]["schema_version"]["const"],
        psecheck_report::SCHEMA_VERSION
    );
    assert_eq!(psecheck_report::SCHEMA_VERSION, "1.1");
}

#[test]
fn reports_are_valid_against_the_schema() {
    let schema: Value =
        serde_json::from_str(&psecheck_report::json_schema()).expect("the schema is JSON");
    let stated = ViewingCondition::Stated {
        screen_width_mm: 1210,
        screen_height_mm: 680,
        viewing_distance_mm: 2500,
    };
    let reports = [
        Report::new(
            "0.1.0",
            input(),
            video(),
            default_viewing_condition(),
            vec![itu(), wcag(), nhk(), iso()],
        ),
        Report::new("0.1.0", input(), video(), stated, vec![]),
    ];

    for report in reports {
        let json: Value =
            serde_json::from_str(&report.expect("consistent").to_json()).expect("JSON");
        let mut errors = Vec::new();
        check(&schema, &schema, &json, "", &mut errors);
        assert!(errors.is_empty(), "{errors:#?}");
    }
}

#[test]
fn the_schema_check_finds_a_wrong_report() {
    let schema: Value =
        serde_json::from_str(&psecheck_report::json_schema()).expect("the schema is JSON");
    let mut json: Value = serde_json::from_str(
        &Report::new(
            "0.1.0",
            input(),
            video(),
            default_viewing_condition(),
            vec![itu()],
        )
        .expect("consistent")
        .to_json(),
    )
    .expect("JSON");
    json["schema_version"] = Value::from("0.9");
    json["rule_sets"][0]["verdict"] = Value::from("unknown");
    json["input"]["sha3_256"] = Value::from("ABC");
    json["video"]["width"] = Value::from(-1);
    json["rule_sets"][0]["failures"][0]["area"]["region"] = serde_json::json!({ "type": "circle" });
    json["viewing_condition"]
        .as_object_mut()
        .expect("an object")
        .remove("display_width_css_px");
    json["rule_sets"][0]["extra"] = Value::from(1);

    let mut errors = Vec::new();
    check(&schema, &schema, &json, "", &mut errors);

    assert_eq!(
        errors,
        [
            "/input/sha3_256: does not match the digest pattern",
            "/rule_sets/0/failures/0/area/region: matches 0 of the alternatives, not exactly 1",
            "/rule_sets/0/verdict: matches 0 of the alternatives, not exactly 1",
            "/rule_sets/0: has a key the schema does not name: extra",
            "/schema_version: is not the constant",
            "/video/width: is below the minimum",
            "/viewing_condition: matches 0 of the alternatives, not exactly 1",
        ]
    );
}

/// Checks `value` against `schema` for the keywords the generated schema uses, and fails on any
/// keyword it does not know, so a new keyword can't pass unchecked. It is stricter than the
/// schema in one way: an object key that neither the schema nor a schema it refers to names is
/// an error, because the report itself must not write keys its schema does not describe.
fn check(root: &Value, schema: &Value, value: &Value, path: &str, errors: &mut Vec<String>) {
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
