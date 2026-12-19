//! Closed repair contract.
//!
//! Each row names an issue, the public entry point, and the result the
//! contract requires. A red row is a wrong entry point or a wrong outcome.
//! Do not change `src/` to make one of these pass. A request to replace
//! the result is an amendment, not a bug.
//!
//! Issues #321, #322, #323, #328, #332, #333, and #335 are not frozen here.
//! Those pulls replace today's outcome.

use argmend::{
    RepairError, RepairOptions, RepairOutcome, RepairRequest, normalize, repair_args, repair_json,
};
use serde_json::{Value, json};

fn value_of(result: Result<argmend::Repaired, RepairError>, label: &str) -> Value {
    result
        .unwrap_or_else(|err| panic!("{label}: expected Ok, got {err}"))
        .value
}

fn err_of(result: Result<argmend::Repaired, RepairError>, label: &str) -> String {
    result.expect_err(label).to_string()
}

fn norm(value: &Value, schema: &Value) -> Result<argmend::Repaired, RepairError> {
    normalize(value, schema)
}

fn args(raw: &str, schema: &Value) -> Result<argmend::Repaired, RepairError> {
    repair_args(&RepairRequest::new("tool", raw, Some(schema)))
}

fn unfixable(raw: &str) -> String {
    match repair_json(raw) {
        RepairOutcome::Unfixable(reason) => reason,
        other => panic!("{raw}: expected Unfixable, got {other:?}"),
    }
}

fn repaired_json(raw: &str) -> Value {
    match repair_json(raw) {
        RepairOutcome::Valid(value) | RepairOutcome::Repaired { value, .. } => value,
        other => panic!("{raw}: expected a value, got {other:?}"),
    }
}

fn assert_trailing(raw: &str) {
    let reason = unfixable(raw);
    assert!(
        reason.starts_with("parse failed after all repairs:"),
        "#340 {raw}: {reason}"
    );
    assert!(
        reason.contains("trailing characters"),
        "#340 {raw}: {reason}"
    );
}

fn string_format(name: &str) -> Value {
    json!({"type": "string", "format": name})
}

#[test]
fn issue_340_an_extra_closer_stays_unfixable() {
    assert_trailing(r#"{"a":1}}"#);
    assert_trailing(r#"{"a":1}}}"#);
    let array = unfixable(r#"{"a":[1]]}"#);
    assert!(
        array.starts_with("parse failed after all repairs:"),
        "#340 {array}"
    );
    assert_eq!(
        repaired_json(r#"{"a":"x}"}"#),
        json!({"a": "x}"}),
        "#340 a closer inside a string stays in the string"
    );
}

#[test]
fn issues_327_and_341_an_unknown_format_stays_unevaluated() {
    for name in [
        "uri",
        "uri-reference",
        "date-time",
        "date",
        "uuid",
        "hostname",
        "ipv6",
        "iri",
        "time",
        "duration",
        "regex",
        "email-address-custom",
    ] {
        let err = err_of(norm(&json!("example"), &string_format(name)), name);
        assert_eq!(err, "format was not evaluated", "#327 #341 {name}");
    }
    let err = err_of(
        norm(&json!("1"), &json!({"type": "string", "format": "int64"})),
        "int64 on a string",
    );
    assert_eq!(err, "format was not evaluated", "#327 int64 on a string");
}

#[test]
fn issue_329_email_accepts_a_doubled_dot() {
    for address in ["a@b.co", "A@B.CO", "a@b..co"] {
        let value = value_of(norm(&json!(address), &string_format("email")), address);
        assert_eq!(value, address, "#329 {address}");
    }
    let ipv4 = value_of(norm(&json!("192.168.0.1"), &string_format("ipv4")), "ipv4");
    assert_eq!(ipv4, "192.168.0.1", "#329 ipv4");
    for address in ["not-an-email", "a@b.co.", "a@.b.co", "a@b", "1.2.3.256"] {
        let schema = if address == "1.2.3.256" {
            string_format("ipv4")
        } else {
            string_format("email")
        };
        let err = err_of(norm(&json!(address), &schema), address);
        assert_eq!(err, "value does not match format", "#329 {address}");
    }
}

#[test]
fn issue_342_an_unchanged_value_skips_keywords() {
    let cases = [
        (
            json!({"n": 1}),
            json!({"type": "object", "properties": {"n": {"type": "integer", "minimum": 5}}}),
        ),
        (
            json!({"n": 4}),
            json!({"type": "object", "properties": {"n": {"type": "integer", "multipleOf": 3}}}),
        ),
        (
            json!({"n": 5}),
            json!({"type": "object", "properties": {"n": {"type": "integer", "exclusiveMinimum": 5}}}),
        ),
        (
            json!({"s": "abcdef"}),
            json!({"type": "object", "properties": {"s": {"type": "string", "maxLength": 3}}}),
        ),
        (json!([1]), json!({"type": "array", "minItems": 2})),
        (json!([1, 1]), json!({"type": "array", "uniqueItems": true})),
        (
            json!([1, 2]),
            json!({"type": "array", "contains": {"const": 3}}),
        ),
        (
            json!({"a": 1}),
            json!({"type": "object", "dependentRequired": {"a": ["b"]}}),
        ),
        (
            json!({"content": "hi"}),
            json!({"type": "object", "properties": {"content": {"type": "string"}}, "required": ["path", "content"]}),
        ),
    ];
    for (value, schema) in cases {
        let kept = value_of(norm(&value, &schema), "#342");
        assert_eq!(kept, value, "#342 unchanged {value}");
    }
    let err = err_of(
        norm(&json!("1"), &json!({"type": "integer", "minimum": 5})),
        "#342 rewritten bound",
    );
    assert!(!err.is_empty(), "#342 a rewritten integer is still checked");
}

#[test]
fn issue_337_a_fraction_on_an_integer_stays_a_number() {
    let integer = json!({"type": "object", "properties": {"n": {"type": "integer"}}});
    let number = json!({"type": "object", "properties": {"n": {"type": "number"}}});
    let half = value_of(norm(&json!({"n": 1.5}), &integer), "1.5");
    assert_eq!(half["n"].as_f64(), Some(1.5), "#337 1.5");
    assert!(half["n"].as_i64().is_none(), "#337 1.5 is not an integer");
    let ten = value_of(
        norm(&serde_json::from_str(r#"{"n":10.5}"#).unwrap(), &integer),
        "10.5",
    );
    assert_eq!(ten["n"].as_f64(), Some(10.5), "#337 10.5");
    let exact = value_of(
        norm(&serde_json::from_str(r#"{"n":10.0}"#).unwrap(), &integer),
        "10.0",
    );
    assert_eq!(exact["n"], 10, "#337 10.0");
    let text = value_of(norm(&json!({"n": "10"}), &integer), "string 10");
    assert_eq!(text["n"], 10, "#337 string 10");
    let kept = value_of(
        norm(&serde_json::from_str(r#"{"n":10.5}"#).unwrap(), &number),
        "number property",
    );
    assert_eq!(kept["n"].as_f64(), Some(10.5), "#337 number property");
    let fraction = value_of(norm(&json!({"n": "10.5"}), &integer), "string fraction");
    assert_eq!(fraction["n"], "10.5", "#337 string 10.5");

    let schema = json!({"type": "object", "properties": {"offset": {"type": "integer"}}});
    let repaired = args("{offset: 10.5}", &schema).expect("#337 repair_args");
    assert_eq!(repaired.value["offset"].as_f64(), Some(10.5));
    assert!(repaired.value["offset"].as_i64().is_none());
}

#[test]
fn issue_338_a_wrapper_tag_stays_unfixable() {
    let invoke = r#"<invoke name="read_file"><parameter name="path">a.rs</parameter></invoke>"#;
    let calls = r#"<function_calls><parameter name="path">a.rs</parameter></function_calls>"#;
    let tool = r#"<tool_call>{"a":1}</tool_call>"#;
    assert!(
        matches!(repair_json(invoke), RepairOutcome::Unfixable(_)),
        "#338 invoke"
    );
    assert!(
        matches!(repair_json(calls), RepairOutcome::Unfixable(_)),
        "#338 function_calls"
    );
    assert!(
        matches!(repair_json(tool), RepairOutcome::Unfixable(_)),
        "#338 tool_call"
    );
    assert_eq!(
        repaired_json(r#"<parameter name="path">a.rs</parameter>"#)["path"],
        "a.rs",
        "#338 a bare parameter list is still read"
    );
}

#[test]
fn issue_339_a_yaml_mapping_stays_unfixable() {
    let schema = json!({
        "type": "object",
        "properties": {
            "path": {"type": "string"},
            "offset": {"type": "integer"}
        }
    });
    let err = args("path: a.rs\noffset: 10", &schema).expect_err("#339");
    assert!(!err.to_string().is_empty());
    let repaired = args("{path: a.rs, offset: 10}", &schema).expect("#339 object");
    assert_eq!(repaired.value["path"], "a.rs");
    assert_eq!(repaired.value["offset"], 10);
}

#[test]
fn issue_324_on_and_off_stay_strings() {
    let boolean = json!({"type": "boolean"});
    for word in ["on", "off", "ON", "enabled"] {
        let value = value_of(norm(&json!(word), &boolean), word);
        assert_eq!(value, word, "#324 {word}");
    }
    assert_eq!(
        value_of(norm(&json!("yes"), &boolean), "yes"),
        true,
        "#324 yes"
    );
    assert_eq!(
        value_of(norm(&json!("1"), &boolean), "boolean 1"),
        true,
        "#324 1 on a boolean"
    );

    let both = json!({"type": ["boolean", "integer"]});
    assert_eq!(
        value_of(norm(&json!("1"), &both), "boolean and integer"),
        1,
        "#324 1 against boolean and integer is the integer"
    );
    assert_eq!(
        value_of(norm(&json!("yes"), &both), "yes and integer"),
        true,
        "#324 yes"
    );
    assert_eq!(
        value_of(norm(&json!("on"), &both), "on and integer"),
        "on",
        "#324 on"
    );

    let three = json!({"type": ["string", "boolean", "integer"]});
    assert_eq!(
        value_of(norm(&json!("1"), &three), "string boolean integer"),
        "1",
        "#324 string union keeps 1"
    );
    assert_eq!(
        value_of(norm(&json!("on"), &three), "on with string"),
        "on",
        "#324 on"
    );

    let schema = json!({"type": "object", "properties": {"flag": {"type": "boolean"}}});
    let on = args("{flag: on}", &schema).expect("#324 on");
    assert_eq!(on.value["flag"], "on");
    let off = args("{flag: off}", &schema).expect("#324 off");
    assert_eq!(off.value["flag"], "off");
}

#[test]
fn issue_331_enum_fold_is_ascii_case_only() {
    let string_enum = |members: Value| json!({"type": "string", "enum": members});
    assert_eq!(
        value_of(
            norm(&json!("in_progress"), &string_enum(json!(["inProgress"]))),
            "underscore"
        ),
        "in_progress",
        "#331 underscore is not case"
    );
    assert_eq!(
        value_of(
            norm(&json!("in-progress"), &string_enum(json!(["inProgress"]))),
            "hyphen"
        ),
        "in-progress",
        "#331 hyphen is not case"
    );
    assert_eq!(
        value_of(
            norm(
                &json!("modify_signature"),
                &string_enum(json!(["modifySignature"]))
            ),
            "snake"
        ),
        "modify_signature",
        "#331 snake_case stays"
    );
    assert_eq!(
        value_of(
            norm(&json!("Add"), &string_enum(json!(["add"]))),
            "one spelling"
        ),
        "add",
        "#331 one ASCII spelling folds"
    );
    assert_eq!(
        value_of(
            norm(&json!("ADD"), &string_enum(json!(["add", "Add"]))),
            "two spellings"
        ),
        "ADD",
        "#331 two case spellings stay"
    );
    let union = json!({"type": ["string", "integer"], "enum": ["add"]});
    assert_eq!(
        value_of(norm(&json!("Add"), &union), "string and integer"),
        "Add",
        "#331 the fold does not run when integer is also allowed"
    );
}

#[test]
fn issue_334_a_unit_word_is_not_seconds() {
    let schema = json!({"type": "object", "properties": {"timeout": {"type": "integer"}}});
    for raw in [
        "{timeout: 30 seconds}",
        "{timeout: 2 minutes}",
        "{timeout: 3sec}",
        "{timeout: 3m}",
        "{timeout: 3S}",
    ] {
        assert!(args(raw, &schema).is_err(), "#334 {raw}");
    }
    let seconds = args("{timeout: 30s}", &schema).expect("#334 30s");
    assert_eq!(seconds.value["timeout"], 30);
    assert_eq!(
        value_of(
            norm(&json!("30s"), &json!({"type": "integer"})),
            "normalize 30s"
        ),
        30,
        "#334 normalize of 30s"
    );
    assert_eq!(
        value_of(
            norm(&json!("30s"), &json!({"type": ["integer", "string"]})),
            "30s with string"
        ),
        "30s",
        "#334 30s stays a string when string is also allowed"
    );
    assert_eq!(
        value_of(
            norm(&json!("30 seconds"), &json!({"type": "string"})),
            "already a string"
        ),
        "30 seconds",
        "#334 normalize of the string is not the repair_args row"
    );
}

#[test]
fn issue_325_the_first_closing_tag_ends_the_body() {
    let cut = repaired_json(r#"<parameter name="content">use </parameter> carefully</parameter>"#);
    assert_eq!(cut["content"], "use", "#325");
    let kept = repaired_json(r#"<parameter name="content">a > b</parameter>"#);
    assert_eq!(kept["content"], "a > b", "#325 a greater-than stays");
}

#[test]
fn issue_326_a_forward_slash_path_is_not_a_root_path() {
    assert!(
        matches!(
            repair_json(r#"{"a":1} /notes.txt"#),
            RepairOutcome::Unfixable(_)
        ),
        "#326 bare /notes.txt"
    );
    assert!(
        matches!(
            repair_json(r#"{"a":1} "/notes.txt""#),
            RepairOutcome::Unfixable(_)
        ),
        "#326 quoted /notes.txt"
    );
    assert!(
        matches!(
            repair_json(r#"{"a":1} www.example.com"#),
            RepairOutcome::Unfixable(_)
        ),
        "#326 hostname"
    );
    assert_eq!(
        repaired_json(r#"{"a":1} \notes.txt"#),
        json!({"a": 1}),
        "#326 backslash root path"
    );
    assert_eq!(
        repaired_json(r#"{"a":1} file.txt"#),
        json!({"a": 1}),
        "#326 one-dot filename"
    );
    assert_eq!(
        repaired_json(r#"{"a":1} C:\temp\a.rs"#),
        json!({"a": 1}),
        "#326 drive path"
    );
}

#[test]
fn issue_330_base64_rejects_whitespace() {
    let base64 = json!({"type": "string", "contentEncoding": "base64"});
    let url = json!({"type": "string", "contentEncoding": "base64url"});
    assert_eq!(
        value_of(norm(&json!("YQ=="), &base64), "YQ=="),
        "YQ==",
        "#330"
    );
    for (label, value) in [("newline", "YQ==\n"), ("wrapped", "YQ==\r\nYQ==")] {
        let err = err_of(norm(&json!(value), &base64), label);
        assert_eq!(err, "value does not match contentEncoding", "#330 {label}");
    }
    assert_eq!(
        err_of(norm(&json!("!!!"), &base64), "not base64"),
        "value does not match contentEncoding",
        "#330"
    );
    assert_eq!(
        err_of(norm(&json!("YQ==\n"), &url), "base64url whitespace"),
        "value does not match contentEncoding",
        "#330 base64url"
    );
}

#[test]
fn issue_336_pattern_properties_do_not_start_the_walk() {
    let only = json!({
        "type": "object",
        "patternProperties": {".*": {"type": "integer"}}
    });
    let kept = value_of(norm(&json!({"a": "1"}), &only), "#336 string");
    assert_eq!(kept["a"], "1", "#336 a stays the string");
    let bad = json!({
        "type": "object",
        "patternProperties": {"[": {"type": "integer"}}
    });
    let unchanged = value_of(norm(&json!({"a": 1}), &bad), "#336 invalid pattern");
    assert_eq!(unchanged, json!({"a": 1}), "#336");
    let walked = json!({
        "type": "object",
        "properties": {"known": {"type": "string"}},
        "patternProperties": {"[": {"type": "integer"}}
    });
    let err = err_of(norm(&json!({"other": 1}), &walked), "#336 walked");
    assert_eq!(err, "patternProperties pattern was not evaluated", "#336");
}

#[test]
fn issue_335_length_on_an_unchanged_object_stays_ok() {
    let schema = json!({
        "type": "object",
        "propertyNames": {"maxLength": 1}
    });
    let value = value_of(norm(&json!({"ab": 1}), &schema), "#335 guard");
    assert_eq!(value, json!({"ab": 1}), "#335 maxLength alone stays Ok");
}

#[test]
fn a_remote_ref_is_not_fetched() {
    let schema = json!({"$ref": "https://example.com/other.json"});
    let err = err_of(norm(&json!({"a": 1}), &schema), "remote ref");
    assert_eq!(err, "remote ref was not evaluated");
    assert!(
        !err.contains("example.com"),
        "the message must not contain the URL"
    );
}

#[test]
fn the_three_switches_stay_off() {
    let options = RepairOptions::default();
    assert!(!options.embedded_json);
    assert!(!options.leading_prose);
    assert!(!options.wrap_scalar);
}
