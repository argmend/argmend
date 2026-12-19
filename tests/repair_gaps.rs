//! Public-entry properties and the schema edges that example tests skipped.
//!
//! The schema checker below is independent on purpose. It does not call
//! `branch_accepts` or `settled`, so a rewrite that lands outside a
//! checkable keyword fails here even when those helpers agree with it.
//! An unchanged subtree is not rechecked: a sibling string that is not a
//! number stays a string, and that value can still violate its schema.

use std::collections::BTreeSet;

use argmend::{
    RepairError, RepairOutcome, RepairRequest, normalize, preview_args, repair_args, repair_json,
};
use proptest::prelude::*;
use serde_json::{Map, Value, json};

fn type_names(schema: &Value) -> Vec<&str> {
    match schema.get("type") {
        Some(Value::String(text)) => vec![text.as_str()],
        Some(Value::Array(items)) => items.iter().filter_map(Value::as_str).collect(),
        _ => Vec::new(),
    }
}

fn type_ok(kind: &str, value: &Value) -> bool {
    match kind {
        "string" => value.is_string(),
        "integer" => value.as_i64().is_some() || value.as_u64().is_some(),
        "number" => value.is_number(),
        "boolean" => value.is_boolean(),
        "null" => value.is_null(),
        "object" => value.is_object(),
        "array" => value.is_array(),
        _ => false,
    }
}

fn u64_keyword(schema: &Value, key: &str) -> Option<u64> {
    let value = schema.get(key)?;
    value
        .as_u64()
        .or_else(|| value.as_i64().and_then(|number| u64::try_from(number).ok()))
}

fn i64_keyword(schema: &Value, key: &str) -> Option<i64> {
    schema.get(key).and_then(Value::as_i64)
}

fn length_violation(schema: &Value, value: &Value) -> Option<String> {
    let text = value.as_str()?;
    let len = u64::try_from(text.chars().count()).unwrap_or(u64::MAX);
    if let Some(max) = u64_keyword(schema, "maxLength")
        && len > max
    {
        return Some(format!("maxLength {max}"));
    }
    if let Some(min) = u64_keyword(schema, "minLength")
        && len < min
    {
        return Some(format!("minLength {min}"));
    }
    None
}

fn bounds_violation(schema: &Value, value: &Value) -> Option<String> {
    let number = value.as_i64()?;
    if let Some(max) = i64_keyword(schema, "maximum")
        && number > max
    {
        return Some(format!("maximum {max}"));
    }
    if let Some(min) = i64_keyword(schema, "minimum")
        && number < min
    {
        return Some(format!("minimum {min}"));
    }
    if let Some(max) = i64_keyword(schema, "exclusiveMaximum")
        && number >= max
    {
        return Some(format!("exclusiveMaximum {max}"));
    }
    if let Some(min) = i64_keyword(schema, "exclusiveMinimum")
        && number <= min
    {
        return Some(format!("exclusiveMinimum {min}"));
    }
    None
}

fn multiple_violation(schema: &Value, value: &Value) -> Option<String> {
    let factor = i64_keyword(schema, "multipleOf")?;
    if factor <= 0 {
        return None;
    }
    let number = value.as_i64()?;
    if number.rem_euclid(factor) != 0 {
        return Some(format!("multipleOf {factor}"));
    }
    None
}

fn unique_violation(schema: &Value, value: &Value) -> Option<String> {
    if schema.get("uniqueItems") != Some(&Value::Bool(true)) {
        return None;
    }
    let items = value.as_array()?;
    let duplicated = items
        .iter()
        .enumerate()
        .any(|(index, item)| items[..index].contains(item));
    duplicated.then(|| "uniqueItems".to_string())
}

fn size_violation(schema: &Value, value: &Value) -> Option<String> {
    if let Some(items) = value.as_array() {
        let len = u64::try_from(items.len()).unwrap_or(u64::MAX);
        if let Some(max) = u64_keyword(schema, "maxItems")
            && len > max
        {
            return Some(format!("maxItems {max}"));
        }
        if let Some(min) = u64_keyword(schema, "minItems")
            && len < min
        {
            return Some(format!("minItems {min}"));
        }
    }
    if let Some(object) = value.as_object() {
        let len = u64::try_from(object.len()).unwrap_or(u64::MAX);
        if let Some(max) = u64_keyword(schema, "maxProperties")
            && len > max
        {
            return Some(format!("maxProperties {max}"));
        }
        if let Some(min) = u64_keyword(schema, "minProperties")
            && len < min
        {
            return Some(format!("minProperties {min}"));
        }
    }
    None
}

fn const_violation(schema: &Value, value: &Value) -> Option<String> {
    let expected = schema.get("const")?;
    (expected != value).then(|| "const".to_string())
}

fn enum_violation(schema: &Value, value: &Value) -> Option<String> {
    let items = schema.get("enum").and_then(Value::as_array)?;
    (!items.contains(value)).then(|| "enum".to_string())
}

fn type_violation(schema: &Value, value: &Value) -> Option<String> {
    let types = type_names(schema);
    if types.is_empty() || types.iter().any(|kind| type_ok(kind, value)) {
        return None;
    }
    Some(format!("type {types:?}"))
}

/// Keywords on this schema object. Applicators and nested values are separate.
fn keyword_violation(schema: &Value, value: &Value) -> Option<String> {
    type_violation(schema, value)
        .or_else(|| const_violation(schema, value))
        .or_else(|| enum_violation(schema, value))
        .or_else(|| bounds_violation(schema, value))
        .or_else(|| multiple_violation(schema, value))
        .or_else(|| length_violation(schema, value))
        .or_else(|| size_violation(schema, value))
        .or_else(|| unique_violation(schema, value))
        .or_else(|| not_violation(schema, value))
}

fn not_violation(schema: &Value, value: &Value) -> Option<String> {
    let excluded = schema.get("not")?;
    if !checkable(excluded) || !fully_accepts(excluded, value) {
        return None;
    }
    Some("not".to_string())
}

fn checkable(schema: &Value) -> bool {
    let Some(map) = schema.as_object() else {
        return schema.is_boolean();
    };
    map.keys().any(|key| {
        matches!(
            key.as_str(),
            "type"
                | "const"
                | "enum"
                | "minimum"
                | "maximum"
                | "exclusiveMinimum"
                | "exclusiveMaximum"
                | "multipleOf"
                | "minLength"
                | "maxLength"
                | "minItems"
                | "maxItems"
                | "minProperties"
                | "maxProperties"
                | "uniqueItems"
                | "properties"
                | "items"
                | "prefixItems"
                | "additionalProperties"
                | "required"
                | "allOf"
                | "anyOf"
                | "oneOf"
                | "if"
                | "not"
        )
    })
}

fn fully_accepts(schema: &Value, value: &Value) -> bool {
    match schema {
        Value::Bool(flag) => *flag,
        Value::Object(_) => {
            keyword_violation(schema, value).is_none()
                && nested_accepts(schema, value)
                && applicator_accepts(schema, value)
        }
        _ => true,
    }
}

fn nested_accepts(schema: &Value, value: &Value) -> bool {
    properties_accept(schema, value)
        && extras_accept(schema, value)
        && elements_accept(schema, value)
        && required_accepts(schema, value)
}

fn properties_accept(schema: &Value, value: &Value) -> bool {
    let Some(props) = schema.get("properties").and_then(Value::as_object) else {
        return true;
    };
    let Some(object) = value.as_object() else {
        return true;
    };
    props.iter().all(|(key, prop_schema)| {
        object
            .get(key)
            .is_none_or(|child| fully_accepts(prop_schema, child))
    })
}

fn extras_accept(schema: &Value, value: &Value) -> bool {
    let Some(extra) = schema.get("additionalProperties") else {
        return true;
    };
    let Some(object) = value.as_object() else {
        return true;
    };
    let known = schema.get("properties").and_then(Value::as_object);
    if extra == &Value::Bool(false) {
        return object
            .keys()
            .all(|key| known.is_some_and(|props| props.contains_key(key)));
    }
    if extra.is_object() {
        return object.iter().all(|(key, child)| {
            known.is_some_and(|props| props.contains_key(key)) || fully_accepts(extra, child)
        });
    }
    true
}

fn elements_accept(schema: &Value, value: &Value) -> bool {
    let Some(items) = value.as_array() else {
        return true;
    };
    if let Some(prefix) = schema.get("prefixItems").and_then(Value::as_array) {
        let tail_ok = items
            .iter()
            .enumerate()
            .all(|(index, item)| match prefix.get(index) {
                Some(position) => fully_accepts(position, item),
                None => match schema.get("items") {
                    Some(Value::Bool(false)) => false,
                    Some(rest) if rest.is_object() => fully_accepts(rest, item),
                    _ => true,
                },
            });
        return tail_ok;
    }
    match schema.get("items") {
        Some(Value::Bool(false)) => items.is_empty(),
        Some(position) if position.is_object() => {
            items.iter().all(|item| fully_accepts(position, item))
        }
        Some(Value::Array(positions)) => items.iter().enumerate().all(|(index, item)| {
            positions
                .get(index)
                .is_none_or(|position| fully_accepts(position, item))
        }),
        _ => true,
    }
}

fn required_accepts(schema: &Value, value: &Value) -> bool {
    let Some(names) = schema.get("required").and_then(Value::as_array) else {
        return true;
    };
    let Some(object) = value.as_object() else {
        return names.is_empty();
    };
    names
        .iter()
        .filter_map(Value::as_str)
        .all(|name| object.contains_key(name))
}

fn applicator_accepts(schema: &Value, value: &Value) -> bool {
    if let Some(branches) = schema.get("allOf").and_then(Value::as_array)
        && !branches.iter().all(|branch| fully_accepts(branch, value))
    {
        return false;
    }
    if let Some(branches) = schema.get("anyOf").and_then(Value::as_array)
        && (branches.is_empty() || !branches.iter().any(|branch| fully_accepts(branch, value)))
    {
        return false;
    }
    if let Some(branches) = schema.get("oneOf").and_then(Value::as_array) {
        let matched = branches
            .iter()
            .filter(|branch| fully_accepts(branch, value))
            .count();
        if matched != 1 {
            return false;
        }
    }
    conditional_accepts(schema, value)
}

fn conditional_accepts(schema: &Value, value: &Value) -> bool {
    let Some(if_schema) = schema.get("if") else {
        return true;
    };
    if fully_accepts(if_schema, value) {
        schema
            .get("then")
            .is_none_or(|then_schema| fully_accepts(then_schema, value))
    } else {
        schema
            .get("else")
            .is_none_or(|else_schema| fully_accepts(else_schema, value))
    }
}

/// Why `after` leaves the schema when it differs from `before`.
/// `None` means the rewrite stayed inside the checkable keywords.
fn rewritten_violation(schema: &Value, before: &Value, after: &Value) -> Option<String> {
    if before == after {
        return None;
    }
    changed_violation(schema, before, after)
}

fn changed_violation(schema: &Value, before: &Value, after: &Value) -> Option<String> {
    if let (Some(before), Some(after)) = (before.as_object(), after.as_object()) {
        return object_violation(schema, before, after);
    }
    if let (Some(before), Some(after)) = (before.as_array(), after.as_array()) {
        return array_violation(schema, before, after);
    }
    if let Some(reason) = length_violation(schema, before) {
        return Some(reason);
    }
    if fully_accepts(schema, after) {
        None
    } else {
        Some(format!("leaf {after}"))
    }
}

fn object_violation(
    schema: &Value,
    before: &Map<String, Value>,
    after: &Map<String, Value>,
) -> Option<String> {
    if let Some(reason) = dropped_allof_property(schema, before, after) {
        return Some(reason);
    }
    if let Some(reason) = keyword_violation(schema, &Value::Object(after.clone())) {
        return Some(reason);
    }
    if let Some(props) = schema.get("properties").and_then(Value::as_object) {
        for (key, prop_schema) in props {
            match (before.get(key), after.get(key)) {
                (Some(prev), Some(next)) if prev != next => {
                    if let Some(reason) = changed_violation(prop_schema, prev, next) {
                        return Some(format!("'{key}': {reason}"));
                    }
                }
                (None, Some(next)) if !fully_accepts(prop_schema, next) => {
                    return Some(format!("'{key}' was added outside its schema"));
                }
                _ => {}
            }
        }
    }
    if let Some(reason) = extra_violation(schema, before, after) {
        return Some(reason);
    }
    if fully_accepts_applicators(schema, &Value::Object(after.clone())) {
        None
    } else {
        Some("object applicators".to_string())
    }
}

/// A successful repair must not delete a key an `allOf` branch lists.
/// `unevaluatedProperties` evaluated that key. `additionalProperties`
/// would reject it, and deleting it is a different outcome.
fn dropped_allof_property(
    schema: &Value,
    before: &Map<String, Value>,
    after: &Map<String, Value>,
) -> Option<String> {
    let unevaluated = schema.get("additionalProperties").is_none()
        && schema.get("unevaluatedProperties") == Some(&Value::Bool(false));
    let additional = schema.get("additionalProperties") == Some(&Value::Bool(false));
    if !unevaluated && !additional {
        return None;
    }
    let named = allof_property_names(schema);
    if let Some(dropped) = before
        .keys()
        .find(|key| !after.contains_key(*key) && named.contains(*key))
    {
        return Some(format!("dropped '{dropped}' named by allOf"));
    }
    if schema_has_unresolved_ref(schema) {
        let dropped = before.keys().find(|key| !after.contains_key(*key))?;
        return Some(format!("dropped '{dropped}' near an unresolved ref"));
    }
    None
}

/// `$ref` or `$dynamicRef` on this object or an applicator branch.
/// A ref that appears only inside unused `$defs` does not count.
fn schema_has_unresolved_ref(schema: &Value) -> bool {
    let Some(map) = schema.as_object() else {
        return false;
    };
    if map.contains_key("$ref") || map.contains_key("$dynamicRef") {
        return true;
    }
    for keyword in ["allOf", "anyOf", "oneOf", "if", "then", "else"] {
        match map.get(keyword) {
            Some(Value::Array(branches)) if branches.iter().any(schema_has_unresolved_ref) => {
                return true;
            }
            Some(child) if schema_has_unresolved_ref(child) => return true,
            _ => {}
        }
    }
    for keyword in ["dependentSchemas", "dependencies"] {
        let Some(deps) = map.get(keyword).and_then(Value::as_object) else {
            continue;
        };
        if deps
            .values()
            .any(|sub| sub.is_object() && schema_has_unresolved_ref(sub))
        {
            return true;
        }
    }
    false
}

fn allof_property_names(schema: &Value) -> BTreeSet<String> {
    let mut names = BTreeSet::new();
    collect_allof_names(schema, &mut names, false);
    names
}

fn collect_allof_names(schema: &Value, names: &mut BTreeSet<String>, in_allof: bool) {
    let Some(map) = schema.as_object() else {
        return;
    };
    if in_allof && let Some(props) = map.get("properties").and_then(Value::as_object) {
        names.extend(props.keys().cloned());
    }
    if let Some(branches) = map.get("allOf").and_then(Value::as_array) {
        for branch in branches {
            collect_allof_names(branch, names, true);
        }
    }
}

fn extra_violation(
    schema: &Value,
    before: &Map<String, Value>,
    after: &Map<String, Value>,
) -> Option<String> {
    let known = schema.get("properties").and_then(Value::as_object);
    let extra = schema.get("additionalProperties")?;
    if extra == &Value::Bool(false) {
        let unknown = after
            .keys()
            .find(|key| known.is_none_or(|props| !props.contains_key(*key)));
        return unknown.map(|key| format!("unknown key '{key}'"));
    }
    let extra_schema = extra.as_object().map(|_| extra)?;
    for (key, next) in after {
        if known.is_some_and(|props| props.contains_key(key)) {
            continue;
        }
        if before.get(key) == Some(next) {
            continue;
        }
        if !fully_accepts(extra_schema, next) {
            return Some(format!("'{key}' additionalProperties"));
        }
    }
    None
}

fn array_violation(schema: &Value, before: &[Value], after: &[Value]) -> Option<String> {
    if let Some(reason) = keyword_violation(schema, &Value::Array(after.to_vec())) {
        return Some(reason);
    }
    let prefix = schema
        .get("prefixItems")
        .and_then(Value::as_array)
        .or_else(|| schema.get("items").and_then(Value::as_array));
    for (index, next) in after.iter().enumerate() {
        let Some(prev) = before.get(index) else {
            return Some(format!("[{index}] was added"));
        };
        if prev == next {
            continue;
        }
        let position = prefix.and_then(|items| items.get(index)).or_else(|| {
            schema
                .get("items")
                .filter(|items| items.is_object() && prefix.is_none())
        });
        if let Some(position) = position
            && let Some(reason) = changed_violation(position, prev, next)
        {
            return Some(format!("[{index}]: {reason}"));
        }
        if prefix.is_some()
            && prefix.is_some_and(|items| index >= items.len())
            && let Some(rest) = schema.get("items").filter(|item| item.is_object())
            && let Some(reason) = changed_violation(rest, prev, next)
        {
            return Some(format!("[{index}]: {reason}"));
        }
    }
    if fully_accepts_applicators(schema, &Value::Array(after.to_vec())) {
        None
    } else {
        Some("array applicators".to_string())
    }
}

fn fully_accepts_applicators(schema: &Value, value: &Value) -> bool {
    let Some(map) = schema.as_object() else {
        return true;
    };
    if map.contains_key("allOf")
        || map.contains_key("anyOf")
        || map.contains_key("oneOf")
        || map.contains_key("if")
    {
        return applicator_accepts(schema, value);
    }
    true
}

fn cases(count: u32) -> ProptestConfig {
    ProptestConfig {
        cases: count,
        ..ProptestConfig::default()
    }
}

fn arb_key() -> impl Strategy<Value = String> {
    prop_oneof![
        Just("a".to_string()),
        Just("b".to_string()),
        Just("n".to_string()),
        Just("m".to_string()),
    ]
}

fn arb_leaf_string() -> impl Strategy<Value = String> {
    prop_oneof![
        Just("1".to_string()),
        Just("0".to_string()),
        Just("2".to_string()),
        Just("11".to_string()),
        Just("-3".to_string()),
        Just("3.0".to_string()),
        Just("true".to_string()),
        Just("false".to_string()),
        Just("null".to_string()),
        Just("01".to_string()),
        Just("hello".to_string()),
        "[a-z]{1,4}",
    ]
}

fn arb_integer_schema() -> impl Strategy<Value = Value> {
    prop_oneof![
        Just(json!({"type": "integer"})),
        (-8i64..8, 0i64..12).prop_map(|(min, span)| {
            json!({"type": "integer", "minimum": min, "maximum": min + span})
        }),
        (1i64..6).prop_map(|factor| json!({"type": "integer", "multipleOf": factor})),
    ]
}

fn arb_schema() -> impl Strategy<Value = Value> {
    let leaf = prop_oneof![
        arb_integer_schema(),
        Just(json!({"type": "boolean"})),
        Just(json!({"type": "number"})),
        Just(json!({"type": "null"})),
        Just(json!({"type": "string"})),
        (0u64..6, 0u64..6).prop_map(|(min, extra)| {
            json!({
                "type": "string",
                "minLength": min,
                "maxLength": min + extra
            })
        }),
        (-5i64..6).prop_map(|number| json!({"const": number})),
        prop::collection::vec(-3i64..5, 1..4).prop_map(|numbers| json!({"enum": numbers})),
    ];
    leaf.prop_recursive(3, 8, 2, |inner| {
        prop_oneof![
            (arb_key(), inner.clone(), any::<bool>()).prop_map(|(key, child, closed)| {
                if closed {
                    json!({
                        "type": "object",
                        "properties": {key: child},
                        "additionalProperties": false
                    })
                } else {
                    json!({"type": "object", "properties": {key: child}})
                }
            }),
            (inner.clone(), prop::option::of(0u64..3)).prop_map(|(child, min_items)| {
                let mut schema = json!({"type": "array", "items": child});
                if let Some(min) = min_items {
                    schema["minItems"] = json!(min);
                    schema["maxItems"] = json!(min + 3);
                }
                schema
            }),
            (inner.clone(), inner.clone())
                .prop_map(|(left, right)| json!({"allOf": [left, right]})),
            (arb_key(), arb_key(), inner.clone(), any::<bool>()).prop_map(
                |(known, extra, child, additional)| {
                    let mut schema = json!({
                        "type": "object",
                        "properties": {known: {"type": "string"}},
                        "allOf": [{"properties": {extra: child}}]
                    });
                    if additional {
                        schema["additionalProperties"] = json!(false);
                    } else {
                        schema["unevaluatedProperties"] = json!(false);
                    }
                    schema
                },
            ),
            (inner.clone(), inner.clone())
                .prop_map(|(left, right)| json!({"anyOf": [left, right]})),
            (inner.clone(), inner.clone())
                .prop_map(|(left, right)| json!({"oneOf": [left, right]})),
            (inner.clone(), inner.clone(), inner.clone()).prop_map(
                |(cond, then_schema, else_schema)| {
                    json!({"if": cond, "then": then_schema, "else": else_schema})
                }
            ),
            (inner.clone(), inner.clone())
                .prop_map(|(first, second)| { json!({"prefixItems": [first, second]}) }),
            inner.prop_map(|child| json!({"not": child})),
        ]
    })
}

fn arb_biased_value() -> impl Strategy<Value = Value> {
    let leaf = prop_oneof![
        Just(Value::Null),
        any::<bool>().prop_map(Value::Bool),
        (-12i64..12).prop_map(|number| json!(number)),
        arb_leaf_string().prop_map(Value::String),
    ];
    leaf.prop_recursive(3, 8, 3, |inner| {
        prop_oneof![
            prop::collection::vec(inner.clone(), 0..3).prop_map(Value::Array),
            (arb_key(), inner.clone(), arb_key(), inner).prop_map(
                |(left, left_value, right, right_value)| {
                    let mut object = Map::new();
                    object.insert(left, left_value);
                    object.insert(right, right_value);
                    Value::Object(object)
                }
            ),
        ]
    })
}

fn arb_any_json() -> impl Strategy<Value = Value> {
    let leaf = prop_oneof![
        Just(Value::Null),
        any::<bool>().prop_map(Value::Bool),
        (-1000i64..1000).prop_map(|number| json!(number)),
        prop::string::string_regex("\\PC{0,8}")
            .expect("unicode string regex")
            .prop_map(Value::String),
    ];
    leaf.prop_recursive(4, 16, 4, |inner| {
        prop_oneof![
            prop::collection::vec(inner.clone(), 0..4).prop_map(Value::Array),
            prop::collection::btree_map("[a-z]{1,3}", inner, 0..3)
                .prop_map(|map| { Value::Object(map.into_iter().collect()) }),
        ]
    })
}

/// A repaired valid document may only turn a Windows path's short
/// escapes back into backslashes.
fn path_backslash_only(before: &Value, after: &Value) -> bool {
    match (before, after) {
        (Value::Array(left), Value::Array(right)) => {
            left.len() == right.len()
                && left
                    .iter()
                    .zip(right)
                    .all(|(item, other)| path_backslash_only(item, other))
        }
        (Value::Object(left), Value::Object(right)) => {
            left.len() == right.len()
                && left.iter().all(|(key, value)| {
                    right
                        .get(key)
                        .is_some_and(|other| path_backslash_only(value, other))
                })
        }
        (Value::String(left), Value::String(right)) => {
            left == right || windows_short_escape_restored(left, right)
        }
        _ => before == after,
    }
}

/// `after` is `before` with only tab, newline, CR, form feed, and
/// backspace expanded to a backslash plus that letter. The expanded
/// controls sit on a drive path or a UNC path, including a path that
/// starts after other text.
fn windows_short_escape_restored(before: &str, after: &str) -> bool {
    if before == after {
        return false;
    }
    if looks_like_windows_path(after) && controls_expanded(before) == after {
        return true;
    }
    embedded_controls_only(before, after)
}

fn controls_expanded(before: &str) -> String {
    let mut restored = String::new();
    for ch in before.chars() {
        match ch {
            '\u{0008}' => restored.push_str("\\b"),
            '\u{000c}' => restored.push_str("\\f"),
            '\n' => restored.push_str("\\n"),
            '\r' => restored.push_str("\\r"),
            '\t' => restored.push_str("\\t"),
            other => restored.push(other),
        }
    }
    restored
}

fn embedded_controls_only(before: &str, after: &str) -> bool {
    let after_chars: Vec<char> = after.chars().collect();
    let mask = drive_value_mask(&after_chars);
    if !mask.iter().any(|on_path| *on_path) {
        return false;
    }
    let mut after_chars = after_chars.into_iter().enumerate();
    let mut changed = false;
    for before_char in before.chars() {
        let Some((index, after_char)) = after_chars.next() else {
            return false;
        };
        if before_char == after_char {
            continue;
        }
        let letter = match before_char {
            '\u{0008}' => 'b',
            '\u{000c}' => 'f',
            '\n' => 'n',
            '\r' => 'r',
            '\t' => 't',
            _ => return false,
        };
        if after_char != '\\' || !mask[index] {
            return false;
        }
        let Some((_, next)) = after_chars.next() else {
            return false;
        };
        if next != letter {
            return false;
        }
        changed = true;
    }
    after_chars.next().is_none() && changed
}

/// Same characters as `is_quoted_path_char`. A drive path in the repaired
/// value uses a real backslash, not the source's escape letter.
fn drive_value_mask(body: &[char]) -> Vec<bool> {
    let mut mask = vec![false; body.len()];
    let mut index = 0;
    while index < body.len() {
        if let Some(end) = drive_value_end(body, index) {
            for slot in &mut mask[index..end] {
                *slot = true;
            }
            index = end;
            continue;
        }
        index += 1;
    }
    mask
}

fn drive_value_end(body: &[char], index: usize) -> Option<usize> {
    if index > 0 && (body[index - 1].is_ascii_alphanumeric() || body[index - 1] == '_') {
        return None;
    }
    let letter = body.get(index).copied()?;
    if !letter.is_ascii_alphabetic() || body.get(index + 1) != Some(&':') {
        return None;
    }
    if body.get(index + 2) != Some(&'\\') && body.get(index + 2) != Some(&'/') {
        return None;
    }
    let mut end = index + 3;
    while end < body.len() && quoted_path_char(body[end]) {
        end += 1;
    }
    Some(end)
}

fn quoted_path_char(ch: char) -> bool {
    ch.is_alphanumeric()
        || matches!(
            ch,
            ' ' | '\\'
                | '/'
                | ':'
                | '.'
                | '-'
                | '_'
                | '~'
                | '$'
                | '('
                | ')'
                | '+'
                | '='
                | '&'
                | '@'
                | '#'
                | '%'
                | '\''
                | ','
                | ';'
                | '!'
                | '?'
                | '*'
                | '['
                | ']'
                | '{'
                | '}'
                | '\u{2019}'
                | '^'
        )
}

fn looks_like_windows_path(text: &str) -> bool {
    let mut chars = text.chars();
    match (chars.next(), chars.next(), chars.next()) {
        (Some(letter), Some(':'), Some('\\' | '/')) if letter.is_ascii_alphabetic() => true,
        (Some('\\'), Some('\\'), _) => true,
        _ => false,
    }
}

#[test]
fn path_round_trip_only_restores_short_escapes() {
    let before = json!({"path": "C:\temp", "note": "ok"});
    let restored = json!({"path": "C:\\temp", "note": "ok"});
    assert!(path_backslash_only(&before, &restored));
    assert!(!path_backslash_only(
        &before,
        &json!({"path": "C:\\other", "note": "ok"})
    ));
    assert!(!path_backslash_only(
        &json!({"path": "hello", "note": "ok"}),
        &json!({"path": "C:\\x", "note": "ok"})
    ));
    assert!(path_backslash_only(
        &json!({"note": "ok"}),
        &json!({"note": "ok"})
    ));
    assert!(!path_backslash_only(
        &json!({"note": "a\tb"}),
        &json!({"note": "a\\tb"})
    ));
    assert!(path_backslash_only(
        &json!({"note": "save it at C:\temp"}),
        &json!({"note": "save it at C:\\temp"})
    ));
    assert!(!path_backslash_only(
        &json!({"note": "save it at home\t"}),
        &json!({"note": "save it at home\\t"})
    ));
    let controls = format!("C:{}\r\u{000c}\u{0008}x", '\n');
    let expanded = "C:\\n\\r\\f\\bx";
    assert!(path_backslash_only(
        &json!({"path": controls}),
        &json!({"path": expanded})
    ));
    assert!(!path_backslash_only(&json!({"n": 1}), &json!({"n": 2})));
}

fn panic_schema(index: u8) -> Value {
    match index % 3 {
        0 => json!({"type": "object", "properties": {"n": {"type": "integer"}}}),
        1 => json!({"type": "array", "items": {"type": "integer", "minimum": 0}}),
        _ => json!({"type": "integer", "minimum": 0, "maximum": 10}),
    }
}

#[test]
fn boolean_true_schema_is_unused_and_false_rejects() {
    let repaired = normalize(&json!("1"), &json!(true)).expect("true schema");
    assert_eq!(repaired.value, json!("1"));
    assert!(repaired.rewrites.is_empty());
    let err = normalize(&json!("1"), &json!(false)).expect_err("false schema");
    assert!(err.to_string().contains("false"), "{err}");
}

#[test]
fn json_text_inside_a_string_stays_a_string() {
    let object = json!({"type": "object", "properties": {"a": {"type": "integer"}}});
    let repaired = normalize(&json!("{\"a\":1}"), &object).expect("object string");
    assert_eq!(repaired.value, json!("{\"a\":1}"));
    assert!(repaired.rewrites.is_empty());

    let array = json!({"type": "array", "items": {"type": "integer"}});
    let repaired = normalize(&json!("[1,2]"), &array).expect("array string");
    assert_eq!(repaired.value, json!("[1,2]"));
    assert!(repaired.rewrites.is_empty());
}

#[test]
fn sibling_ref_does_not_block_a_checkable_type() {
    let schema = json!({"type": "integer", "$ref": "#/$defs/small"});
    let repaired = normalize(&json!("9"), &schema).expect("ref");
    assert_eq!(repaired.value, json!(9));

    let bounded = json!({
        "type": "integer",
        "maximum": 3,
        "$ref": "#/$defs/small"
    });
    let err = normalize(&json!("9"), &bounded).expect_err("maximum");
    assert!(err.to_string().contains("bounds"), "{err}");
    let repaired = normalize(&json!("2"), &bounded).expect("inside");
    assert_eq!(repaired.value, json!(2));
}

#[test]
fn checker_flags_a_drop_beside_an_unresolved_ref() {
    let schema = json!({
        "type": "object",
        "properties": {"path": {"type": "string"}},
        "unevaluatedProperties": false,
        "allOf": [{"$ref": "#/$defs/x"}]
    });
    let before = json!({"path": "a", "line": 3});
    let after = json!({"path": "a"});
    assert_eq!(
        object_violation(
            &schema,
            before.as_object().expect("before"),
            after.as_object().expect("after"),
        )
        .as_deref(),
        Some("dropped 'line' near an unresolved ref")
    );

    let named = json!({
        "unevaluatedProperties": false,
        "allOf": [{
            "properties": {"line": {"type": "integer"}},
            "$ref": "#/$defs/x"
        }]
    });
    assert_eq!(
        object_violation(
            &named,
            before.as_object().expect("before"),
            after.as_object().expect("after"),
        )
        .as_deref(),
        Some("dropped 'line' named by allOf")
    );

    let defs_only = json!({
        "properties": {"path": {"type": "string"}},
        "unevaluatedProperties": false,
        "$defs": {"x": {"$ref": "#/$defs/y"}}
    });
    assert_eq!(
        object_violation(
            &defs_only,
            before.as_object().expect("before"),
            after.as_object().expect("after"),
        ),
        None
    );
}

#[test]
fn missing_required_on_an_object_stays() {
    let schema = json!({
        "type": "object",
        "properties": {"path": {"type": "string"}},
        "required": ["path"]
    });
    let repaired = normalize(&json!({}), &schema).expect("required");
    assert_eq!(repaired.value, json!({}));
    assert!(repaired.rewrites.is_empty());
}

#[test]
fn pattern_mismatch_is_an_error_and_a_match_stays() {
    let schema = json!({"type": "string", "pattern": "^a+$"});
    let err = normalize(&json!("b"), &schema).expect_err("pattern");
    assert_eq!(err.to_string(), "value does not match pattern");
    let repaired = normalize(&json!("aa"), &schema).expect("match");
    assert_eq!(repaired.value, json!("aa"));
    assert!(repaired.rewrites.is_empty());
}

#[test]
fn repaired_bare_key_is_stable() {
    let RepairOutcome::Repaired { value, .. } = repair_json("{a: 1,}") else {
        panic!("bare key should repair");
    };
    assert_eq!(value, json!({"a": 1}));
    let text = serde_json::to_string(&value).expect("serialize");
    match repair_json(&text) {
        RepairOutcome::Valid(again) => assert_eq!(again, value),
        other => panic!("second pass {other:?}"),
    }
}

#[test]
fn unicode_padding_repairs_once() {
    let RepairOutcome::Repaired { value, .. } = repair_json("\u{00a0}{\"a\":1}") else {
        panic!("nbsp should repair");
    };
    assert_eq!(value, json!({"a": 1}));
    let text = serde_json::to_string(&value).expect("serialize");
    match repair_json(&text) {
        RepairOutcome::Valid(again) => assert_eq!(again, value),
        other => panic!("second pass {other:?}"),
    }
}

#[test]
fn checker_rejects_a_dropped_applicator_field() {
    let schema = json!({
        "type": "object",
        "properties": {"path": {"type": "string"}},
        "unevaluatedProperties": false,
        "allOf": [{"properties": {"line": {"type": "integer"}}}]
    });
    let before = json!({"path": "a.rs", "line": "3"});
    let stripped = json!({"path": "a.rs"});
    let reason = rewritten_violation(&schema, &before, &stripped);
    assert!(
        reason.as_ref().is_some_and(|text| text.contains("line")),
        "{reason:?}"
    );

    let repaired = normalize(&before, &schema).expect("keep");
    assert_eq!(repaired.value, json!({"path": "a.rs", "line": 3}));
    assert!(rewritten_violation(&schema, &before, &repaired.value).is_none());

    let additional = json!({
        "type": "object",
        "properties": {"path": {"type": "string"}},
        "additionalProperties": false,
        "allOf": [{"properties": {"line": {"type": "integer"}}}]
    });
    assert_eq!(
        rewritten_violation(&additional, &before, &stripped).as_deref(),
        Some("dropped 'line' named by allOf")
    );
    normalize(&before, &additional).expect_err("additional drops or refuses the line");
}

#[test]
fn checker_rejects_a_number_past_a_nested_maximum() {
    let schema = json!({
        "type": "integer",
        "oneOf": [{"maximum": 3}, {"minimum": 10}]
    });
    normalize(&json!("9"), &schema).expect_err("nine");
    assert_eq!(
        rewritten_violation(&schema, &json!("9"), &json!(9)).as_deref(),
        Some("leaf 9")
    );
    let repaired = normalize(&json!("2"), &schema).expect("inside");
    assert_eq!(repaired.value, json!(2));
    assert!(rewritten_violation(&schema, &json!("2"), &repaired.value).is_none());
}

#[test]
fn checker_allows_an_unchanged_sibling_that_is_not_a_number() {
    let schema = json!({
        "type": "object",
        "properties": {
            "n": {"type": "integer"},
            "m": {"type": "integer"}
        }
    });
    let before = json!({"n": "hello", "m": "1"});
    let after = json!({"n": "hello", "m": 1});
    assert!(rewritten_violation(&schema, &before, &after).is_none());
}

#[test]
fn checker_rejects_a_value_that_matches_two_integer_branches() {
    let schema = json!({"oneOf": [{"type": "integer"}, {"type": "integer"}]});
    assert_eq!(
        rewritten_violation(&schema, &json!("1"), &json!(1)).as_deref(),
        Some("leaf 1")
    );
}

#[test]
fn checker_rejects_a_short_string_that_was_coerced_away() {
    let schema = json!({"type": "integer", "minLength": 5});
    assert_eq!(
        rewritten_violation(&schema, &json!("1"), &json!(1)).as_deref(),
        Some("minLength 5")
    );
    assert!(rewritten_violation(&schema, &json!("100000"), &json!(100000)).is_none());
}

#[test]
fn a_string_property_is_not_an_object_after_all_of() {
    let schema = json!({
        "allOf": [{
            "properties": {
                "b": {
                    "properties": {"n": {"type": "integer"}},
                    "type": "object"
                }
            }
        }],
        "properties": {"b": {"type": "string"}},
        "type": "object",
        "unevaluatedProperties": false
    });
    let value = json!({"b": {"n": "1"}});
    let err = normalize(&value, &schema).expect_err("string is not an object");
    assert_eq!(
        err.to_string(),
        "/b: coerced value does not match the schema type"
    );
}

proptest! {
    #![proptest_config(cases(256))]

    #[test]
    fn valid_json_round_trips(value in arb_any_json()) {
        let text = serde_json::to_string(&value).expect("serialize");
        for raw in [text.clone(), format!("\n{text}"), format!(" {text} ")] {
            match repair_json(&raw) {
                RepairOutcome::Valid(parsed) => prop_assert_eq!(parsed, value.clone()),
                RepairOutcome::Repaired { value: repaired, repairs } => {
                    prop_assert_ne!(&repaired, &value);
                    prop_assert!(
                        repairs
                            .iter()
                            .any(|item| item.detail.contains("windows path")),
                        "{raw:?} {repairs:?}"
                    );
                    prop_assert!(
                        path_backslash_only(&value, &repaired),
                        "before={value} after={repaired}"
                    );
                    let again = serde_json::to_string(&repaired).expect("serialize");
                    match repair_json(&again) {
                        RepairOutcome::Valid(stable) => prop_assert_eq!(stable, repaired),
                        other => prop_assert!(false, "{again:?} -> {other:?}"),
                    }
                }
                other => prop_assert!(false, "{raw:?} -> {other:?}"),
            }
        }
    }

    #[test]
    fn repaired_value_is_stable(raw in prop::string::string_regex("\\PC{0,80}").unwrap()) {
        if let RepairOutcome::Repaired { value, .. } = repair_json(&raw) {
            let text = serde_json::to_string(&value).expect("serialize");
            match repair_json(&text) {
                RepairOutcome::Valid(again) => prop_assert_eq!(again, value),
                other => prop_assert!(false, "second pass {other:?} for {raw:?}"),
            }
        }
    }

    #[test]
    fn repair_entries_do_not_panic(
        raw in prop::string::string_regex("\\PC{0,80}").unwrap(),
        schema in arb_schema(),
        index in 0u8..3,
    ) {
        let _ = repair_json(&raw);
        let fixed = panic_schema(index);
        for chosen in [&schema, &fixed] {
            let _ = normalize(&json!(raw), chosen);
            if let RepairOutcome::Valid(value) | RepairOutcome::Repaired { value, .. } = repair_json(&raw) {
                let _ = normalize(&value, chosen);
            }
            let _ = repair_args(&RepairRequest::new("probe", &raw, Some(chosen)));
        }
        let _ = repair_args(&RepairRequest::new("", &raw, None));
    }

    #[test]
    fn changed_schema_result_stays_inside_checkable_keywords(
        value in arb_biased_value(),
        schema in arb_schema(),
    ) {
        let Ok(repaired) = normalize(&value, &schema) else {
            return Ok(());
        };
        if repaired.value == value && repaired.rewrites.is_empty() {
            return Ok(());
        }
        let violation = rewritten_violation(&schema, &value, &repaired.value);
        prop_assert!(
            violation.is_none(),
            "schema={schema}\nbefore={value}\nafter={}\nreason={violation:?}",
            repaired.value
        );
    }
}

fn colon_value_reason(raw: &str, forbidden_key: &str) -> Option<String> {
    match repair_json(raw) {
        RepairOutcome::Repaired { value, .. } | RepairOutcome::Valid(value) => {
            let Some(object) = value.as_object() else {
                return Some(format!("colon value {raw} is not an object"));
            };
            if object.len() != 1 {
                return Some(format!("colon value {raw} has {} keys", object.len()));
            }
            let Some(text) = object.values().next().and_then(Value::as_str) else {
                return Some(format!("colon value {raw} is not a string"));
            };
            if !text.contains(":\\") && !text.contains("://") {
                return Some(format!("colon value {raw} dropped the path"));
            }
            if object.contains_key(forbidden_key) {
                return Some(format!("colon value {raw} kept key {forbidden_key}"));
            }
            None
        }
        other => Some(format!("colon value {raw} -> {other:?}")),
    }
}

#[test]
fn neighbor_colon_in_a_value() {
    let raw = "{note: see http://example.com/a}";
    assert_eq!(colon_value_reason(raw, "http"), None, "{raw}");
    match repair_json(raw) {
        RepairOutcome::Repaired { value, .. } => {
            assert_eq!(value["note"], "see http://example.com/a");
        }
        other => panic!("{raw} -> {other:?}"),
    }
}

fn xml_shape_reason(raw: &str, name: &str, body: &str, prose: bool) -> Option<String> {
    match repair_json(raw) {
        RepairOutcome::Repaired { value, repairs } => {
            let Some(text) = value.get(name).and_then(Value::as_str) else {
                return Some(format!("{raw} missing {name}"));
            };
            if text != body {
                return Some(format!("{raw} -> {text:?}"));
            }
            let noted = repairs
                .iter()
                .any(|item| item.detail == "removed trailing prose");
            if noted != prose {
                return Some(format!("{raw} prose note {noted}"));
            }
            None
        }
        other => Some(format!("{raw} -> {other:?}")),
    }
}

fn xml_between_tags_reason(raw: &str) -> Option<String> {
    match repair_json(raw) {
        RepairOutcome::Unfixable(reason)
            if reason.contains("trailing text after xml parameters") =>
        {
            None
        }
        other => Some(format!("{raw} -> {other:?}")),
    }
}

#[test]
fn neighbor_xml_parameter() {
    assert_eq!(
        xml_shape_reason(
            r#"<parameter name=path note="x">src</parameter>"#,
            "path",
            "src",
            false
        ),
        None
    );
    assert_eq!(
        xml_shape_reason(
            r#"<parameter name="file">a.rs</parameter> thanks"#,
            "file",
            "a.rs",
            true
        ),
        None
    );
    assert_eq!(
        xml_between_tags_reason(
            r#"<parameter name="a">1</parameter> and <parameter name="b">2</parameter>"#
        ),
        None
    );
}

proptest! {
    #![proptest_config(cases(32))]

    #[test]
    fn xml_parameter_shapes_keep_the_name(
        shorthand in proptest::bool::ANY,
        attribute in proptest::bool::ANY,
        self_close in proptest::bool::ANY,
        tail in proptest::bool::ANY,
        name in "[a-z]{1,4}",
        body in "[a-z]{1,4}",
    ) {
        let attr = if attribute { " note=\"x\"" } else { "" };
        let raw = if self_close {
            if shorthand {
                format!("<parameter=\"{name}\"{attr}/>")
            } else {
                format!("<parameter name={name}{attr}/>")
            }
        } else if shorthand {
            format!("<parameter=\"{name}\"{attr}>{body}</parameter>")
        } else {
            format!("<parameter name={name}{attr}>{body}</parameter>")
        };
        let raw = if tail {
            format!("{raw} thanks")
        } else {
            raw
        };
        let expected = if self_close { "" } else { body.as_str() };
        prop_assert_eq!(xml_shape_reason(&raw, &name, expected, tail), None);
    }
}

fn object_tail_reason(raw: &str, key: &str, expected: &Value) -> Option<String> {
    match repair_json(raw) {
        RepairOutcome::Repaired { value, repairs } => {
            if value.get(key) != Some(expected) {
                return Some(format!("{raw} -> {value}"));
            }
            if !repairs
                .iter()
                .any(|item| item.detail == "removed trailing prose")
            {
                return Some(format!("{raw} missing prose note"));
            }
            None
        }
        other => Some(format!("{raw} -> {other:?}")),
    }
}

fn array_tail_reason(raw: &str, item: &str) -> Option<String> {
    match repair_json(raw) {
        RepairOutcome::Repaired { value, repairs } => {
            if value
                .as_array()
                .and_then(|items| items.first())
                .and_then(Value::as_str)
                != Some(item)
            {
                return Some(format!("{raw} -> {value}"));
            }
            if !repairs
                .iter()
                .any(|item| item.detail == "removed trailing prose")
            {
                return Some(format!("{raw} missing prose note"));
            }
            None
        }
        other => Some(format!("{raw} -> {other:?}")),
    }
}

fn stays_unfixable(raw: &str) -> Option<String> {
    match repair_json(raw) {
        RepairOutcome::Unfixable(_) => None,
        other => Some(format!("{raw} -> {other:?}")),
    }
}

#[test]
fn neighbor_trailing_tail() {
    let one = Value::String("a.rs".to_string());
    assert_eq!(
        object_tail_reason(r#"{"path":"a.rs"} ../a.rs"#, "path", &one),
        None
    );
    assert_eq!(stays_unfixable(r#"{"a":1} www.example.com"#), None);
    assert_eq!(stays_unfixable(r#"{"a":1} 'hello'"#), None);
    assert_eq!(stays_unfixable("[TODO] fix it"), None);
}

proptest! {
    #![proptest_config(cases(32))]

    #[test]
    fn a_trailing_tail_is_prose(letter in "[CDE]", word in "[a-z]{1,4}") {
        prop_assume!(!matches!(word.as_str(), "true" | "null"));
        let path = Value::String("a.rs".to_string());
        let relative = format!(r#"{{"path":"a.rs"}} ../{word}.rs"#);
        prop_assert_eq!(object_tail_reason(&relative, "path", &path), None);
        let drive = format!(r#"{{"path":"a.rs"}} {letter}:\a.rs"#);
        prop_assert_eq!(object_tail_reason(&drive, "path", &path), None);
        let number = Value::from(1);
        let label = format!(r#"{{"a":1}} {word}: note"#);
        prop_assert_eq!(object_tail_reason(&label, "a", &number), None);
        let array = format!(r#"["{word}.txt"] done now"#);
        prop_assert_eq!(array_tail_reason(&array, &format!("{word}.txt")), None);
    }
}

fn typed_token_reason(raw: &str, schema: &Value, key: &str, expected: &Value) -> Option<String> {
    let request = RepairRequest::new("tool", raw, Some(schema));
    match repair_args(&request) {
        Ok(repaired) => {
            if repaired.value.get(key) != Some(expected) {
                return Some(format!("{raw} -> {}", repaired.value));
            }
            None
        }
        Err(err) => Some(format!("{raw} -> {err}")),
    }
}

#[test]
fn neighbor_typed_token() {
    let schema = json!({
        "type": "object",
        "properties": {"command": {"type": "string"}}
    });
    let text = Value::String("0x00ff".to_string());
    assert_eq!(
        typed_token_reason("{command: 0x00ff}", &schema, "command", &text),
        None
    );
    assert!(matches!(
        repair_json("{command: echo hi}"),
        RepairOutcome::Unfixable(_)
    ));
    let union = json!({
        "type": "object",
        "properties": {"n": {"type": ["string", "integer"]}}
    });
    let kept = normalize(&json!({"n": "3s"}), &union).expect("union");
    assert_eq!(kept.value["n"], "3s");
}

proptest! {
    #![proptest_config(cases(32))]

    #[test]
    fn a_typed_token_follows_the_property(
        hex in "[0-9a-f]{1,4}",
        seconds in 1u8..20,
        word in "Yes|No",
    ) {
        let string_schema = json!({
            "type": "object",
            "properties": {"command": {"type": "string"}}
        });
        let text = Value::String(format!("0x{hex} go"));
        let raw = format!("{{command: 0x{hex} go}}");
        prop_assert_eq!(typed_token_reason(&raw, &string_schema, "command", &text), None);
        let integer_schema = json!({
            "type": "object",
            "properties": {"timeout": {"type": "integer"}}
        });
        let number = Value::from(seconds);
        let raw = format!("{{timeout: {seconds}s}}");
        prop_assert_eq!(typed_token_reason(&raw, &integer_schema, "timeout", &number), None);
        let boolean_schema = json!({
            "type": "object",
            "properties": {"force": {"type": "boolean"}}
        });
        let bit = Value::Bool(word == "Yes");
        let raw = format!("{{force: {word}}}");
        prop_assert_eq!(typed_token_reason(&raw, &boolean_schema, "force", &bit), None);
        let enum_schema = json!({
            "type": "object",
            "properties": {"op": {"type": "string", "enum": ["add", "list"]}}
        });
        let member = Value::String("list".to_string());
        prop_assert_eq!(
            typed_token_reason("{op: List}", &enum_schema, "op", &member),
            None
        );
    }
}

fn path_fold_reason(key: &str, renamed: bool) -> Option<String> {
    let schema = json!({
        "type": "object",
        "properties": {"path": {"type": "string"}}
    });
    let value = json!({key: "a.rs"});
    match normalize(&value, &schema) {
        Ok(repaired) => {
            if renamed {
                if repaired.value.get("path").and_then(Value::as_str) != Some("a.rs") {
                    return Some(format!("{key} -> {}", repaired.value));
                }
                return None;
            }
            if repaired.value.get(key).and_then(Value::as_str) != Some("a.rs") {
                return Some(format!("{key} renamed {}", repaired.value));
            }
            None
        }
        Err(err) => Some(format!("{key} -> {err}")),
    }
}

#[test]
fn neighbor_path_fold() {
    assert_eq!(path_fold_reason("File-Path", true), None);
    assert_eq!(path_fold_reason("fileName", false), None);
    assert_eq!(path_fold_reason("cmd", false), None);
    let two = json!({
        "type": "object",
        "properties": {
            "path": {"type": "string"},
            "file": {"type": "string"}
        }
    });
    assert!(normalize(&json!({"filepath": "a.rs"}), &two).is_err());
}

proptest! {
    #![proptest_config(cases(32))]

    #[test]
    fn a_folded_path_key_renames_to_path(key in "File-Path|FILEPATH|pathName|filename") {
        prop_assert_eq!(path_fold_reason(&key, true), None);
    }
}

fn ipv4_reason(text: &str, bad: bool) -> Option<String> {
    let schema = json!({"type": "string", "format": "ipv4"});
    match normalize(&json!(text), &schema) {
        Ok(repaired) if !bad && repaired.value == text => None,
        Err(err) if bad && err.to_string().contains("value does not match format") => None,
        other => Some(format!("{text} -> {other:?}")),
    }
}

#[test]
fn neighbor_format_and_property_names() {
    assert_eq!(ipv4_reason("999.1.1.1", true), None);
    assert_eq!(ipv4_reason("127.0.0.1", false), None);
    let date = json!({"type": "string", "format": "date"});
    let err = normalize(&json!("b"), &date).expect_err("date");
    assert!(
        err.to_string().contains("format was not evaluated"),
        "{err}"
    );
    let names = json!({"propertyNames": {"pattern": "^a"}});
    let missed = normalize(&json!({"b": 1}), &names).expect_err("pattern miss");
    assert_eq!(missed.to_string(), "propertyNames pattern does not match");
    let hit = normalize(&json!({"a": 1}), &names).expect("pattern hit");
    assert_eq!(hit.value, json!({"a": 1}));
    assert!(hit.rewrites.is_empty());
    let length = json!({"propertyNames": {"maxLength": 1}});
    let kept = normalize(&json!({"ab": 1}), &length).expect("unchanged length");
    assert_eq!(kept.value, json!({"ab": 1}));
    assert!(kept.rewrites.is_empty());
}

proptest! {
    #![proptest_config(cases(32))]

    #[test]
    fn a_bad_ipv4_octet_is_rejected(octet in 0u16..300u16) {
        let text = format!("1.2.3.{octet}");
        let bad = !(0..=255).contains(&octet);
        prop_assert_eq!(ipv4_reason(&text, bad), None);
    }
}

#[test]
fn ipv4_accepts_the_ends_of_the_octet_range() {
    assert_eq!(ipv4_reason("1.2.3.0", false), None);
    assert_eq!(ipv4_reason("1.2.3.255", false), None);
    assert_eq!(ipv4_reason("1.2.3.256", true), None);
    assert_eq!(ipv4_reason("1.2.3.01", true), None);
    assert_eq!(ipv4_reason("01.2.3.4", true), None);
}

fn triple_quote_reason(raw: &str, expected: &str) -> Option<String> {
    match repair_json(raw) {
        RepairOutcome::Repaired { value, .. } | RepairOutcome::Valid(value) => {
            let Some(text) = value.get("content").and_then(Value::as_str) else {
                return Some(format!("{raw} has no content"));
            };
            if text != expected {
                return Some(format!("{raw} -> {text:?}"));
            }
            None
        }
        other => Some(format!("{raw} -> {other:?}")),
    }
}

#[test]
fn neighbor_triple_quote_escape() {
    assert_eq!(
        triple_quote_reason(r#"{"content": """hello\tworld"""}"#, "hello\tworld"),
        None
    );
}

proptest! {
    #![proptest_config(cases(32))]

    #[test]
    fn a_triple_quoted_escape_is_the_control(letter in "[ntrbf]") {
        let control = match letter.as_str() {
            "n" => "\n",
            "t" => "\t",
            "r" => "\r",
            "b" => "\u{0008}",
            "f" => "\u{000c}",
            _ => "",
        };
        prop_assert_ne!(control, "");
        let raw = format!("{{\"content\": \"\"\"hello\\{letter}world\"\"\"}}");
        let expected = format!("hello{control}world");
        prop_assert_eq!(triple_quote_reason(&raw, &expected), None);
    }
}

fn final_backslash_reason(raw: &str) -> Option<String> {
    match repair_json(raw) {
        RepairOutcome::Repaired { value, .. } | RepairOutcome::Valid(value) => {
            let Some(text) = value
                .as_object()
                .and_then(|object| object.values().find_map(Value::as_str))
            else {
                return Some(format!("{raw} has no string"));
            };
            if !text.ends_with('\\') {
                return Some(format!("{raw} -> {text:?}"));
            }
            None
        }
        other => Some(format!("{raw} -> {other:?}")),
    }
}

#[test]
fn neighbor_final_backslash() {
    assert_eq!(
        final_backslash_reason(r#"{"content":"ends with \", "n": 1}"#),
        None
    );
}

proptest! {
    #![proptest_config(cases(32))]

    #[test]
    fn a_final_backslash_stays_one_character(key in "[a-z]{1,3}") {
        let raw = format!("{{\"{key}\":\"ends with \\\"}}");
        prop_assert_eq!(final_backslash_reason(&raw), None);
    }
}

fn escape_beside_path_reason(letter: char) -> Option<String> {
    let control = match letter {
        'n' => '\n',
        't' => '\t',
        'r' => '\r',
        'b' => '\u{0008}',
        'f' => '\u{000c}',
        _ => return Some(format!("unknown escape {letter}")),
    };
    let raw = format!("{{\"content\":\"C:\\temp\\a.txt\\{letter}more\"}}");
    match repair_json(&raw) {
        RepairOutcome::Repaired { value, .. } | RepairOutcome::Valid(value) => {
            let Some(text) = value.get("content").and_then(Value::as_str) else {
                return Some(format!("{raw} has no content string"));
            };
            let expected = format!("C:\\temp\\a.txt{control}more");
            if text != expected {
                return Some(format!("{raw} -> {text:?}, want {expected:?}"));
            }
            None
        }
        other => Some(format!("{raw} -> {other:?}")),
    }
}

#[test]
fn neighbor_escape_beside_a_path() {
    assert_eq!(escape_beside_path_reason('f'), None);
}

proptest! {
    #![proptest_config(cases(32))]

    #[test]
    fn escape_beside_a_path_stays_an_escape(letter in "[ntrbf]") {
        let ch = letter.chars().next().expect("one letter");
        prop_assert_eq!(escape_beside_path_reason(ch), None);
    }
}

proptest! {
    #![proptest_config(cases(32))]

    #[test]
    fn colon_in_a_value_keeps_the_drive_or_url(
        letter in "[CDE]",
        scheme in "http|https|file",
        word in "[a-z]{1,4}",
    ) {
        let drive = format!("{{cmd: {word} {letter}:\\seg\\a.txt}}");
        prop_assert_eq!(colon_value_reason(&drive, &letter), None);
        let url = format!("{{note: {word} {scheme}://host/a}}");
        prop_assert_eq!(colon_value_reason(&url, &scheme), None);
    }
}

fn sibling_minimum_reason(minimum: i64) -> Option<String> {
    let schema = json!({
        "$ref": "#/$defs/num",
        "minimum": minimum,
        "$defs": {"num": {"type": "integer"}}
    });
    match normalize(&json!("1"), &schema) {
        Err(err) if minimum > 1 && err.to_string().contains("bounds") => None,
        Ok(repaired) if minimum <= 1 && repaired.value == json!(1) => None,
        other => Some(format!("minimum {minimum} -> {other:?}")),
    }
}

#[test]
fn neighbor_local_ref_sibling() {
    assert_eq!(sibling_minimum_reason(2), None);
    let dynamic = json!({
        "$dynamicRef": "#/$defs/num",
        "$defs": {"num": {"type": "integer"}}
    });
    let repaired = normalize(&json!("1"), &dynamic).expect("dynamic");
    assert_eq!(repaired.value, 1);
    let remote = json!({"$ref": "https://example.com/other.json"});
    let err = normalize(&json!("1"), &remote).expect_err("remote");
    assert_eq!(err.to_string(), "remote ref was not evaluated");
    assert!(!err.to_string().contains("example.com"));
    let missing = json!({"$ref": "#/$defs/num", "$defs": {}});
    let kept = normalize(&json!("1"), &missing).expect("missing");
    assert_eq!(kept.value, "1");
    let positive = json!({"$dynamicRef": "#positive"});
    let kept = normalize(&json!("5"), &positive).expect("anchor");
    assert_eq!(kept.value, "5");
}

proptest! {
    #![proptest_config(cases(32))]

    #[test]
    fn a_sibling_minimum_uses_the_bounds_sentence(minimum in 2i64..34) {
        prop_assert_eq!(sibling_minimum_reason(minimum), None);
    }
}

fn preview_truncated_reason(col: i64) -> Option<String> {
    let raw = format!("{{path: \"a.rs\", line: 12, col: {col}");
    let preview = preview_args(&raw);
    if preview.complete {
        return Some(format!("{raw} was complete"));
    }
    let Some(value) = preview.value else {
        return Some(format!("{raw} had no value"));
    };
    if value.get("path").and_then(Value::as_str) != Some("a.rs")
        || value.get("line") != Some(&json!(12))
        || value.get("col") != Some(&json!(col))
    {
        return Some(format!("{raw} -> {value}"));
    }
    if !matches!(repair_json(&raw), RepairOutcome::Unfixable(_)) {
        return Some(format!("{raw} was repaired"));
    }
    None
}

#[test]
fn neighbor_preview_path_and_trailing_number() {
    assert_eq!(preview_truncated_reason(3), None);
    let closed = r#"{"path":"D:\data\a.txt"}"#;
    let preview = preview_args(closed);
    assert!(preview.complete, "{preview:?}");
    match repair_json(closed) {
        RepairOutcome::Repaired { value, .. } | RepairOutcome::Valid(value) => {
            assert_eq!(preview.value.as_ref(), Some(&value));
        }
        other => panic!("{other:?}"),
    }
    let open = preview_args(r#"{"path":"C:\dir\a^\notes"#);
    assert!(open.value.is_none());
    assert!(!open.complete);
}

proptest! {
    #![proptest_config(cases(32))]

    #[test]
    fn a_truncated_object_keeps_the_last_number(col in 0i64..32) {
        prop_assert_eq!(preview_truncated_reason(col), None);
    }
}

fn escaped_quote_before_key(prefix: &str, key: &str) -> Option<String> {
    let raw = format!(r#"{{"a":"{prefix}\",","{key}":1}}"#);
    let expected = format!("{prefix}\",");
    match repair_json(&raw) {
        RepairOutcome::Valid(value) => {
            if value.get("a").and_then(Value::as_str) != Some(expected.as_str()) {
                return Some(format!("{raw} a -> {value}"));
            }
            if value.get(key) != Some(&json!(1)) {
                return Some(format!("{raw} {key} -> {value}"));
            }
            None
        }
        other => Some(format!("{raw} -> {other:?}")),
    }
}

proptest! {
    #![proptest_config(cases(32))]

    #[test]
    fn an_escaped_quote_before_a_key_stays(
        prefix in "[A-Za-z]{0,6}",
        key in "[a-z]{1,3}",
    ) {
        prop_assume!(key != "a");
        prop_assert_eq!(escaped_quote_before_key(&prefix, &key), None);
    }
}

fn leading_number_phrase(word: &str) -> Option<String> {
    let schema = json!({
        "type": "object",
        "properties": {
            "note": {"type": "string"},
            "timeout": {"type": "integer"}
        }
    });
    let phrase = format!("{{note: 42 {word}}}");
    let number = "{note: 42, timeout: 3}";
    let expected = format!("42 {word}");
    let phrase_value = repair_args(&RepairRequest::new("tool", &phrase, Some(&schema)));
    let number_value = repair_args(&RepairRequest::new("tool", number, Some(&schema)));
    match (phrase_value, number_value) {
        (Ok(phrase_value), Ok(number_value)) => {
            if phrase_value.value.get("note").and_then(Value::as_str) != Some(expected.as_str()) {
                return Some(format!("{phrase} -> {}", phrase_value.value));
            }
            if number_value.value.get("note") != Some(&json!(42))
                || number_value.value.get("timeout") != Some(&json!(3))
            {
                return Some(format!("{number} -> {}", number_value.value));
            }
            None
        }
        other => Some(format!("{word} -> {other:?}")),
    }
}

proptest! {
    #![proptest_config(cases(32))]

    #[test]
    fn a_leading_number_is_a_phrase_until_the_next_key(word in "[a-z]{3,6}") {
        prop_assume!(word != "timeout");
        prop_assert_eq!(leading_number_phrase(&word), None);
    }
}

fn non_hex_prefix(suffix: &str) -> Option<String> {
    let schema = json!({
        "type": "object",
        "properties": {"command": {"type": "string"}}
    });
    for prefix in ["0x", "0X"] {
        let raw = format!("{{command: {prefix}{suffix}}}");
        let expected = format!("{prefix}{suffix}");
        match repair_args(&RepairRequest::new("tool", &raw, Some(&schema))) {
            Ok(repaired)
                if repaired.value.get("command").and_then(Value::as_str)
                    == Some(expected.as_str()) => {}
            other => return Some(format!("{raw} -> {other:?}")),
        }
    }
    None
}

proptest! {
    #![proptest_config(cases(32))]

    #[test]
    fn a_non_hex_0x_prefix_is_a_phrase(suffix in "[G-Z]{1,3}") {
        prop_assert_eq!(non_hex_prefix(&suffix), None);
    }
}

fn sibling_minimum_inside_allof(bound: i64) -> Option<String> {
    let schema = json!({
        "$defs": {"Num": {"type": "number", "maximum": 100}},
        "$ref": "#/$defs/Num",
        "allOf": [{"minimum": bound}],
        "maximum": 100
    });
    let at = bound.to_string();
    let below = (bound - 1).to_string();
    match normalize(&json!(at), &schema) {
        Ok(repaired) if repaired.value == json!(bound) => {}
        other => return Some(format!("bound {bound} -> {other:?}")),
    }
    match normalize(&json!(below), &schema) {
        Err(err) if err.to_string().contains("bounds") => None,
        other => Some(format!("below {below} -> {other:?}")),
    }
}

proptest! {
    #![proptest_config(cases(32))]

    #[test]
    fn a_sibling_minimum_inside_allof_is_applied(bound in 1i64..30) {
        prop_assert_eq!(sibling_minimum_inside_allof(bound), None);
    }
}

fn email_one_at(local: &str, label: &str) -> Option<String> {
    let schema = json!({"type": "string", "format": "email"});
    let ok = format!("{local}@{label}.co");
    let bad = format!("{local}@{label}@{label}.co");
    match normalize(&json!(ok), &schema) {
        Ok(repaired) if repaired.value == ok => {}
        other => return Some(format!("{ok} -> {other:?}")),
    }
    match normalize(&json!(bad), &schema) {
        Err(err) if err.to_string().contains("value does not match format") => None,
        other => Some(format!("{bad} -> {other:?}")),
    }
}

proptest! {
    #![proptest_config(cases(32))]

    #[test]
    fn an_email_domain_has_one_at_sign(local in "[a-z]{1,4}", label in "[a-z]{1,4}") {
        prop_assert_eq!(email_one_at(&local, &label), None);
    }
}

fn non_path_slash(word: &str) -> Option<String> {
    let bare = format!(r#"{{"a":1}} Note: "n/{word}""#);
    if !matches!(repair_json(&bare), RepairOutcome::Unfixable(_)) {
        return Some(format!("{bare} was repaired"));
    }
    let url = format!(r#"{{"a":1}} Note: "https://{word}.example/a""#);
    match repair_json(&url) {
        RepairOutcome::Repaired { value, repairs }
            if value.get("a") == Some(&json!(1))
                && repairs
                    .iter()
                    .any(|item| item.detail == "removed trailing prose") =>
        {
            None
        }
        other => Some(format!("{url} -> {other:?}")),
    }
}

proptest! {
    #![proptest_config(cases(32))]

    #[test]
    fn a_non_path_slash_stays_unfixable(word in "[a-z]{1,3}") {
        prop_assert_eq!(non_path_slash(&word), None);
    }
}

fn example_remote_ref(label: &str) -> Option<String> {
    let schema = json!({
        "type": "integer",
        "examples": [{"$ref": format!("https://{label}.example/s.json")}]
    });
    match normalize(&json!("1"), &schema) {
        Ok(repaired) if repaired.value == json!(1) => None,
        other => Some(format!("{label} -> {other:?}")),
    }
}

proptest! {
    #![proptest_config(cases(32))]

    #[test]
    fn an_example_remote_ref_does_not_fail_normalize(label in "[a-z]{1,4}") {
        prop_assert_eq!(example_remote_ref(&label), None);
    }
}

#[test]
fn a_hyphenated_or_dotted_key_ends_a_string_phrase() {
    let schema = json!({
        "type": "object",
        "properties": {
            "note": {"type": "string"},
            "file-path": {"type": "integer"},
            "file.path": {"type": "integer"},
            "timeout": {"type": "integer"}
        }
    });
    let repaired = repair_args(&RepairRequest::new(
        "tool",
        "{note: 42, file-path: 1}",
        Some(&schema),
    ))
    .expect("file-path");
    assert_eq!(repaired.value["note"], 42);
    assert_eq!(repaired.value["file-path"], 1);
    let repaired = repair_args(&RepairRequest::new(
        "tool",
        "{note: 42, file-path : 1}",
        Some(&schema),
    ))
    .expect("space before colon");
    assert_eq!(repaired.value["note"], 42);
    assert_eq!(repaired.value["file-path"], 1);
    let repaired = repair_args(&RepairRequest::new(
        "tool",
        "{note: 42, file.path: 1}",
        Some(&schema),
    ))
    .expect("file.path");
    assert_eq!(repaired.value["note"], 42);
    assert_eq!(repaired.value["file.path"], 1);
    let repaired = repair_args(&RepairRequest::new(
        "tool",
        r"{note: see C:\temp, timeout: 3}",
        Some(&schema),
    ))
    .expect("drive");
    assert_eq!(repaired.value["note"], "see C:\\temp");
    assert_eq!(repaired.value["timeout"], 3);
    let repaired = repair_args(&RepairRequest::new(
        "tool",
        "{note: see http://example.com/a, timeout: 3}",
        Some(&schema),
    ))
    .expect("scheme");
    assert_eq!(repaired.value["note"], "see http://example.com/a");
    assert_eq!(repaired.value["timeout"], 3);
}

#[test]
fn an_escaped_quote_closes_before_a_hyphenated_key() {
    match repair_json(r#"{"a":"ends \","content-type":1}"#) {
        RepairOutcome::Repaired { value, .. } | RepairOutcome::Valid(value) => {
            assert_eq!(value["a"], "ends \\");
            assert_eq!(value["content-type"], 1);
        }
        other => panic!("content-type -> {other:?}"),
    }
    match repair_json("{\"a\":\"ends \\\",\"content-type\"\t:1}") {
        RepairOutcome::Repaired { value, .. } | RepairOutcome::Valid(value) => {
            assert_eq!(value["a"], "ends \\");
            assert_eq!(value["content-type"], 1);
        }
        other => panic!("tab before colon -> {other:?}"),
    }
}

#[test]
fn a_apostrophe_key_ends_a_phrase_and_closes_a_quote() {
    let schema = json!({
        "type": "object",
        "properties": {
            "note": {"type": "string"},
            "owner's": {"type": "integer"}
        }
    });
    let repaired = repair_args(&RepairRequest::new(
        "tool",
        "{note: 42, owner's: 1}",
        Some(&schema),
    ))
    .expect("apostrophe");
    assert_eq!(repaired.value["note"], 42);
    assert_eq!(repaired.value["owner's"], 1);
    match repair_json(r#"{"a":"ends \","owner's":1}"#) {
        RepairOutcome::Repaired { value, .. } | RepairOutcome::Valid(value) => {
            assert_eq!(value["a"], "ends \\");
            assert_eq!(value["owner's"], 1);
        }
        other => panic!("owner's -> {other:?}"),
    }
}

fn connector_key_visible(key: &str) -> Option<String> {
    let schema = json!({
        "type": "object",
        "properties": {
            "note": {"type": "string"},
            key: {"type": "integer"}
        }
    });
    let raw = format!("{{note: 42, {key}: 1}}");
    match repair_args(&RepairRequest::new("tool", &raw, Some(&schema))) {
        Ok(repaired) => {
            if repaired.value.get("note") != Some(&json!(42)) {
                return Some(format!("{raw} note -> {}", repaired.value));
            }
            if repaired.value.get(key) != Some(&json!(1)) {
                return Some(format!("{raw} {key} -> {}", repaired.value));
            }
        }
        Err(err) => return Some(format!("{raw} -> {err}")),
    }
    let quoted = format!(r#"{{"a":"ends \","{key}":1}}"#);
    match repair_json(&quoted) {
        RepairOutcome::Repaired { value, .. } | RepairOutcome::Valid(value) => {
            if value.get("a").and_then(Value::as_str) != Some("ends \\") {
                return Some(format!("{quoted} a -> {value}"));
            }
            if value.get(key) != Some(&json!(1)) {
                return Some(format!("{quoted} {key} -> {value}"));
            }
            None
        }
        other => Some(format!("{quoted} -> {other:?}")),
    }
}

proptest! {
    #![proptest_config(cases(32))]

    #[test]
    fn a_connector_key_is_visible(
        head in "[a-z]{2,4}",
        mark in "[-.']",
        tail in "[a-z]{1,4}",
        seconds in 1u8..20,
    ) {
        let key = format!("{head}{mark}{tail}");
        prop_assume!(!matches!(
            key.as_str(),
            "note" | "timeout" | "true" | "false" | "null"
        ));
        prop_assert_eq!(connector_key_visible(&key), None);
        prop_assert_eq!(connector_key_keeps_seconds(&key, seconds), None);
    }
}

fn connector_key_keeps_seconds(key: &str, seconds: u8) -> Option<String> {
    let schema = json!({
        "type": "object",
        "properties": {
            key: {"type": "string"},
            "timeout": {"type": "integer"}
        }
    });
    let raw = format!("{{{key}: a.txt, timeout: {seconds}s}}");
    let number = Value::from(seconds);
    match repair_args(&RepairRequest::new("tool", &raw, Some(&schema))) {
        Ok(repaired) => {
            if repaired.value.get(key).and_then(Value::as_str) != Some("a.txt") {
                return Some(format!("{raw} {key} -> {}", repaired.value));
            }
            if repaired.value.get("timeout") != Some(&number) {
                return Some(format!("{raw} timeout -> {}", repaired.value));
            }
            None
        }
        Err(err) => Some(format!("{raw} -> {err}")),
    }
}

#[test]
fn a_hyphenated_key_does_not_drop_the_later_integer() {
    let schema = json!({
        "type": "object",
        "properties": {
            "file-path": {"type": "string"},
            "timeout": {"type": "integer"}
        }
    });
    let repaired = repair_args(&RepairRequest::new(
        "tool",
        "{file-path: a.txt, timeout: 3s}",
        Some(&schema),
    ))
    .expect("file-path");
    assert_eq!(repaired.value["file-path"], "a.txt");
    assert_eq!(repaired.value["timeout"], 3);
    let dollars = json!({
        "type": "object",
        "properties": {"$timeout": {"type": "integer"}}
    });
    let repaired = repair_args(&RepairRequest::new(
        "tool",
        "{$timeout: 3s}",
        Some(&dollars),
    ))
    .expect("$timeout");
    assert_eq!(repaired.value["$timeout"], 3);
    let both = json!({
        "type": "object",
        "properties": {
            "$label": {"type": "string"},
            "timeout": {"type": "integer"}
        }
    });
    let repaired = repair_args(&RepairRequest::new(
        "tool",
        "{$label: hi, timeout: 3s}",
        Some(&both),
    ))
    .expect("$label");
    assert_eq!(repaired.value["$label"], "hi");
    assert_eq!(repaired.value["timeout"], 3);
}

#[test]
fn a_dotted_key_keeps_the_following_seconds() {
    let schema = json!({
        "type": "object",
        "properties": {
            "retry.count": {"type": "string"},
            "timeout": {"type": "integer"}
        }
    });
    let repaired = repair_args(&RepairRequest::new(
        "tool",
        "{retry.count: n, timeout: 3s}",
        Some(&schema),
    ))
    .expect("retry.count");
    assert_eq!(repaired.value["retry.count"], "n");
    assert_eq!(repaired.value["timeout"], 3);
}

#[test]
fn a_non_ascii_key_keeps_the_following_seconds() {
    let schema = json!({
        "type": "object",
        "properties": {
            "aé": {"type": "string"},
            "timeout": {"type": "integer"}
        }
    });
    let repaired = repair_args(&RepairRequest::new(
        "tool",
        "{aé: n, timeout: 3s}",
        Some(&schema),
    ))
    .expect("aé");
    assert_eq!(repaired.value["aé"], "n");
    assert_eq!(repaired.value["timeout"], 3);
}

#[test]
fn a_string_property_quotes_a_non_json_number() {
    let schema = json!({
        "type": "object",
        "properties": {"note": {"type": "string"}}
    });
    let note = |raw: &str| repair_args(&RepairRequest::new("tool", raw, Some(&schema))).expect(raw);
    assert_eq!(note("{note: 1.2.3}").value["note"], "1.2.3");
    assert_eq!(note("{note: 1-2}").value["note"], "1-2");
    assert_eq!(note("{note: 01}").value["note"], "01");
    assert_eq!(note("{note: 00}").value["note"], "00");
    assert_eq!(note("{note: 42}").value["note"], 42);
    let scientific = note("{note: 1e-2}");
    assert_eq!(scientific.value["note"].as_f64(), Some(0.01));
    assert!(scientific.value["note"].as_str().is_none());
    assert_eq!(note("{note: 1e+2}").value["note"].as_f64(), Some(100.0));
    let dotted = note("{note: 1.}");
    assert_eq!(dotted.value["note"].as_f64(), Some(1.0));
    assert!(
        dotted
            .rewrites
            .iter()
            .any(|item| item.detail == "filled a trailing decimal dot"),
        "{:?}",
        dotted.rewrites
    );
    assert_eq!(note("{note: 0}").value["note"], 0);
    assert_eq!(note("{note: 0.5}").value["note"].as_f64(), Some(0.5));

    let kept = normalize(&json!("01"), &json!({"type": "integer"})).expect("01");
    assert_eq!(kept.value, "01");
    assert!(kept.value.as_str().is_some());

    let count = json!({
        "type": "object",
        "properties": {"count": {"type": "integer"}}
    });
    assert!(
        repair_args(&RepairRequest::new("tool", "{count: 01}", Some(&count))).is_err(),
        "leading zero must not become an integer"
    );

    let command_int = json!({
        "type": "object",
        "properties": {"command": {"type": "integer"}}
    });
    let command_str = json!({
        "type": "object",
        "properties": {"command": {"type": "string"}}
    });
    assert_eq!(
        repair_args(&RepairRequest::new(
            "tool",
            "{command: 0x10}",
            Some(&command_int)
        ))
        .expect("hex")
        .value["command"],
        16
    );
    assert_eq!(
        repair_args(&RepairRequest::new(
            "tool",
            "{command: 0x10}",
            Some(&command_str)
        ))
        .expect("hex text")
        .value["command"],
        "0x10"
    );
}

fn broken_number_phrase(valid: &str, broken: &str) -> Option<String> {
    let schema = json!({
        "type": "object",
        "properties": {"note": {"type": "string"}}
    });
    let raw = format!("{{note: {valid}}}");
    match repair_args(&RepairRequest::new("tool", &raw, Some(&schema))) {
        Ok(repaired)
            if repaired.value["note"].is_number() && repaired.value["note"].as_str().is_none() => {}
        other => return Some(format!("{raw} -> {other:?}")),
    }
    let raw = format!("{{note: {broken}}}");
    match repair_args(&RepairRequest::new("tool", &raw, Some(&schema))) {
        Ok(repaired) if repaired.value["note"].as_str() == Some(broken) => None,
        other => Some(format!("{raw} -> {other:?}")),
    }
}

proptest! {
    #![proptest_config(cases(32))]

    #[test]
    fn a_broken_number_is_a_string_phrase(
        n in 1i32..30,
        sign in "[+-]",
        exp in 0i32..6,
        k in 1i32..9,
        which in 0u8..3,
    ) {
        let valid = format!("{n}e{sign}{exp}");
        let broken = match which {
            0 => format!("1.2.{k}"),
            1 => format!("{n}-{k}"),
            _ => format!("0{k}"),
        };
        prop_assert_eq!(broken_number_phrase(&valid, &broken), None);
    }
}

fn repaired_string(raw: &str) -> String {
    match repair_json(raw) {
        RepairOutcome::Repaired { value, .. } | RepairOutcome::Valid(value) => value
            .as_str()
            .unwrap_or_else(|| panic!("{raw} -> {value}"))
            .to_string(),
        other => panic!("{raw} -> {other:?}"),
    }
}

#[test]
fn a_doubled_backslash_in_triple_quotes_stays_a_letter() {
    let text = repaired_string(r#""""C:\temp\file""""#);
    assert_eq!(text, "C:\\temp\\file");
    assert_eq!(
        text.chars().map(u32::from).collect::<Vec<_>>(),
        vec![67, 58, 92, 116, 101, 109, 112, 92, 102, 105, 108, 101]
    );
    let temp = repaired_string(r#""""C:\\temp""""#);
    assert_eq!(temp, "C:\\temp");
    assert!(!temp.contains('\t'));
    let word = repaired_string(r#""""C:\\new""""#);
    assert_eq!(word, "C:\\new");
    assert!(!word.contains('\n'));
    assert_eq!(repaired_string(r#""""hello\tworld""""#), "hello\tworld");
    let backspace = repaired_string(r#""""pre\\bpost""""#);
    assert_eq!(backspace, "pre\\bpost");
    assert!(!backspace.contains('\u{0008}'));
}

proptest! {
    #![proptest_config(cases(32))]

    #[test]
    fn a_doubled_backslash_before_a_control_letter_stays_a_letter(letter in "[ntrbf]") {
        let control = match letter.as_str() {
            "n" => "\n",
            "t" => "\t",
            "r" => "\r",
            "b" => "\u{0008}",
            "f" => "\u{000c}",
            _ => "",
        };
        prop_assert_ne!(control, "");
        let raw = format!(r#"{{"content": """pre\\{letter}post"""}}"#);
        let expected = format!("pre\\{letter}post");
        prop_assert_ne!(&expected, &format!("pre{control}post"));
        prop_assert_eq!(triple_quote_reason(&raw, &expected), None);
    }
}

#[test]
fn a_boolean_digit_does_not_win_over_integer() {
    for types in [json!(["boolean", "integer"]), json!(["integer", "boolean"])] {
        let schema = json!({"type": types});
        let one = normalize(&json!("1"), &schema).expect("1");
        assert_eq!(one.value, 1, "{types}");
        assert!(
            one.rewrites
                .iter()
                .any(|item| item.detail == "integer string 1"),
            "{types} {:?}",
            one.rewrites
        );
        let zero = normalize(&json!("0"), &schema).expect("0");
        assert_eq!(zero.value, 0, "{types}");
        assert!(
            zero.rewrites
                .iter()
                .any(|item| item.detail == "integer string 0"),
            "{types} {:?}",
            zero.rewrites
        );
        assert_eq!(normalize(&json!("2"), &schema).expect("2").value, 2);
        let yes = normalize(&json!("yes"), &schema).expect("yes");
        assert_eq!(yes.value, true);
        assert!(
            yes.rewrites
                .iter()
                .any(|item| item.detail == "boolean string yes"),
            "{:?}",
            yes.rewrites
        );
    }
    let boolean = json!({"type": "boolean"});
    let one = normalize(&json!("1"), &boolean).expect("boolean 1");
    assert_eq!(one.value, true);
    assert!(
        one.rewrites
            .iter()
            .any(|item| item.detail == "boolean string 1"),
        "{:?}",
        one.rewrites
    );
    let zero = normalize(&json!("0"), &boolean).expect("boolean 0");
    assert_eq!(zero.value, false);
    assert!(
        zero.rewrites
            .iter()
            .any(|item| item.detail == "boolean string 0"),
        "{:?}",
        zero.rewrites
    );
    let branch = json!({
        "anyOf": [{"type": "integer"}, {"type": "boolean"}]
    });
    let one = normalize(&json!("1"), &branch).expect("anyOf 1");
    assert_eq!(one.value, "1");
    assert!(one.rewrites.is_empty(), "{:?}", one.rewrites);
    let zero = normalize(&json!("0"), &branch).expect("anyOf 0");
    assert_eq!(zero.value, "0");
    assert!(zero.rewrites.is_empty(), "{:?}", zero.rewrites);

    let number = json!({"type": ["number", "boolean"]});
    let zero = normalize(&json!("0"), &number).expect("number 0");
    assert_eq!(zero.value, 0);
    assert!(!zero.value.is_boolean());
    assert!(
        zero.rewrites
            .iter()
            .any(|item| item.detail == "number string 0"),
        "{:?}",
        zero.rewrites
    );
    let one = normalize(&json!("1"), &number).expect("number 1");
    assert_eq!(one.value.as_f64(), Some(1.0));
    assert!(
        one.rewrites
            .iter()
            .any(|item| item.detail == "number string 1"),
        "{:?}",
        one.rewrites
    );
    let with_string = json!({"type": ["string", "boolean", "integer"]});
    let kept = normalize(&json!("1"), &with_string).expect("string union");
    assert_eq!(kept.value, "1");
    assert!(kept.rewrites.is_empty(), "{:?}", kept.rewrites);
}

#[test]
fn a_repeated_spelling_is_one_enum_member() {
    let repeated = json!({
        "type": "string",
        "const": "list",
        "enum": ["list"]
    });
    let repaired = normalize(&json!("LIST"), &repeated).expect("const");
    assert_eq!(repaired.value, "list");
    assert!(
        repaired
            .rewrites
            .iter()
            .any(|item| item.detail == "enum list"),
        "{:?}",
        repaired.rewrites
    );

    let twice = json!({"type": "string", "enum": ["list", "list"]});
    assert_eq!(
        normalize(&json!("LIST"), &twice).expect("twice").value,
        "list"
    );

    let mixed = json!({"type": "string", "enum": ["list", "List"]});
    let repaired = normalize(&json!("LIST"), &mixed).expect("mixed");
    assert_eq!(repaired.value, "LIST");
    assert!(repaired.rewrites.is_empty(), "{:?}", repaired.rewrites);

    let both = json!({
        "type": "string",
        "const": "list",
        "enum": ["list", "List"]
    });
    let repaired = normalize(&json!("LIST"), &both).expect("const and two spellings");
    assert_eq!(repaired.value, "LIST");
    assert!(repaired.rewrites.is_empty(), "{:?}", repaired.rewrites);

    let same = json!({"type": "string", "enum": ["List", "List"]});
    let repaired = normalize(&json!("list"), &same).expect("List");
    assert_eq!(repaired.value, "List");
    assert!(
        repaired
            .rewrites
            .iter()
            .any(|item| item.detail == "enum List"),
        "{:?}",
        repaired.rewrites
    );
}

fn prepared_field(schema: &Value, raw: &str, key: &str, expected: &Value) -> Result<(), String> {
    match repair_args(&RepairRequest::new("tool", raw, Some(schema))) {
        Ok(repaired) if repaired.value.get(key) == Some(expected) => Ok(()),
        other => Err(format!("{raw} -> {other:?}")),
    }
}

#[test]
fn a_tool_wrapper_prepares_a_phrase_and_an_integer_suffix() {
    let inner = json!({
        "type": "object",
        "properties": {
            "command": {"type": "string"},
            "timeout": {"type": "integer"}
        }
    });
    let wrappers = [
        inner.clone(),
        json!({"type": "function", "function": {"name": "t", "parameters": inner}}),
        json!({"type": "function", "name": "t", "parameters": inner}),
        json!({"name": "t", "input_schema": inner}),
        json!({"name": "t", "inputSchema": inner}),
        json!({"name": "t", "description": "d", "parameters": inner}),
        json!({"$defs": {"Args": inner}, "$ref": "#/$defs/Args"}),
        json!({"definitions": {"Args": inner}, "$ref": "#/definitions/Args"}),
    ];
    for schema in &wrappers {
        assert_eq!(
            prepared_field(schema, "{command: echo hi}", "command", &json!("echo hi")),
            Ok(()),
            "{schema}"
        );
        assert_eq!(
            prepared_field(schema, "{timeout: 3s}", "timeout", &json!(3)),
            Ok(()),
            "{schema}"
        );
    }
}

#[test]
fn a_remote_ref_is_not_fetched() {
    let schema = json!({"$ref": "https://example.com/s.json"});
    let err = repair_args(&RepairRequest::new("", r#"{"a":1}"#, Some(&schema)))
        .expect_err("empty tool name");
    assert_eq!(err.to_string(), "remote ref was not evaluated");
    assert!(matches!(err, RepairError::Ambiguous(_)));
    assert!(!err.to_string().contains("example.com"));
    let err = repair_args(&RepairRequest::new("tool", "{timeout: 3s}", Some(&schema)))
        .expect_err("named");
    assert_eq!(err.to_string(), "tool 'tool': remote ref was not evaluated");
    assert!(!err.to_string().contains("expected , or }"));
    assert!(!err.to_string().contains("example.com"));
}

#[test]
fn a_remote_ref_inside_examples_still_prepares() {
    let schema = json!({
        "type": "object",
        "properties": {"timeout": {"type": "integer"}},
        "examples": [{"$ref": "https://example.com/s.json"}]
    });
    let repaired =
        repair_args(&RepairRequest::new("tool", "{timeout: 3s}", Some(&schema))).expect("examples");
    assert_eq!(repaired.value["timeout"], 3);
}

#[test]
fn a_property_ref_strips_the_integer_suffix() {
    let schema = json!({
        "type": "object",
        "properties": {"timeout": {"$ref": "#/$defs/Secs"}},
        "$defs": {"Secs": {"type": "integer"}}
    });
    let repaired = repair_args(&RepairRequest::new("tool", "{timeout: 3s}", Some(&schema)))
        .expect("property ref");
    assert_eq!(repaired.value["timeout"], 3);
}
