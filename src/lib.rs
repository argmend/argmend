//! Argmend repairs broken tool-call arguments into JSON.
//!
//! Callers pass the raw argument string and, when they have it, the tool's
//! JSON schema.
//!
//! Match [`RepairOutcome`], [`RewriteKind`], and [`RepairError`] with a
//! wildcard arm. A later release can add a variant. Build [`RepairRequest`]
//! with [`RepairRequest::new`] so a new field is not required.
//! [`RepairRequest::with_options`] turns off path backslashes, alias
//! renames, or truncation closing. The default keeps those repairs on.
//! `embedded_json` stays off. Set it to parse one JSON string when the
//! schema type is an object or an array. `leading_prose` stays off.
//! Set it and pass the options to [`repair_json_with`] to take one
//! object or array after a prefix. `wrap_scalar` stays off.
//! [`normalize`] uses those defaults. [`normalize_with`] is the same
//! call with explicit switches.
//!
//! [`repair_args`] and [`normalize`] produce JSON. A successful result is
//! not a promise that the schema accepts it. The host still validates
//! before it runs a tool.

mod salvage;
mod schema;
mod syntax;

use serde_json::Value;

pub use schema::{normalize, normalize_with, tool_schema};

/// Result of [`repair_json`].
///
/// Match this with a wildcard arm. A later release can add a variant.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub enum RepairOutcome {
    /// The input parsed. Nothing was rewritten.
    Valid(Value),
    /// The input was rewritten and then parsed.
    Repaired { value: Value, repairs: Vec<Rewrite> },
    /// The input is not JSON this crate can salvage.
    Unfixable(String),
    /// More than one repair was possible, so nothing was chosen.
    Ambiguous(String),
}

/// One recorded rewrite. Valid JSON that needs no schema change has none.
///
/// A later release can add a field. A pattern outside this crate needs `..`.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct Rewrite {
    pub kind: RewriteKind,
    pub detail: String,
    /// JSON pointer for a schema rewrite, such as `/a`. Syntax repairs
    /// leave this empty until the value exists.
    pub pointer: Option<String>,
}

/// Why a rewrite was applied.
///
/// Match this with a wildcard arm. A later release can add a variant.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum RewriteKind {
    Syntax,
    Fence,
    ClosedTruncation,
    XmlParameters,
    Alias,
    BoolString,
    NumberString,
    NullString,
    /// A JSON string became an object or an array.
    JsonString,
    DroppedUnknown,
    /// A string, number, or bool became a one-element array.
    WrappedScalar,
    Empty,
}

/// Which repairs [`repair_args`] may apply.
///
/// Path, alias, and truncation repairs stay on. [`Self::embedded_json`],
/// [`Self::leading_prose`], and [`Self::wrap_scalar`] stay off. Set one
/// field to change that family. The other repairs still run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub struct RepairOptions {
    /// Restore a Windows path backslash inside a string.
    pub path_backslashes: bool,
    /// Rename a path key or an `x-aliases` name.
    pub aliases: bool,
    /// Close a container that was cut off.
    pub truncation: bool,
    /// Parse one JSON string when the schema type is an object or an array.
    ///
    /// Off by default. A string that is not JSON stays a string. `string`
    /// in the schema type keeps the text.
    pub embedded_json: bool,
    /// Take one object or array after leading prose or a `tool_call` tag.
    ///
    /// Off by default. [`repair_json`] leaves that text unfixable.
    /// Set this flag and pass the options to [`repair_json_with`].
    pub leading_prose: bool,
    /// Wrap one string, number, or bool in an array when the schema type
    /// is `array` and not also `object`.
    ///
    /// Off by default. A value that fails the item schema is ambiguous.
    pub wrap_scalar: bool,
    /// Deepest array or object [`normalize`] will walk.
    ///
    /// The default is 128. A higher value lets a caller accept a deeper
    /// tool argument. A value past the chosen limit is
    /// [`RepairError::Unfixable`], not a panic.
    pub max_depth: usize,
}

impl RepairOptions {
    /// Path, alias, and truncation repairs stay on. `embedded_json`,
    /// `leading_prose`, and `wrap_scalar` stay off.
    pub fn new() -> Self {
        Self::default()
    }
}

impl Default for RepairOptions {
    fn default() -> Self {
        Self {
            path_backslashes: true,
            aliases: true,
            truncation: true,
            embedded_json: false,
            leading_prose: false,
            wrap_scalar: false,
            max_depth: schema::NORMALIZE_DEPTH_LIMIT,
        }
    }
}

/// Arguments plus an optional JSON schema.
///
/// Build this with [`RepairRequest::new`]. A later field is not required.
/// [`RepairRequest::with_options`] replaces the repair switches.
#[derive(Debug, Clone, Copy)]
#[non_exhaustive]
pub struct RepairRequest<'a> {
    pub tool_name: &'a str,
    pub raw: &'a str,
    pub schema: Option<&'a Value>,
    /// Repair switches. [`RepairRequest::new`] uses [`RepairOptions::default`]:
    /// path, alias, and truncation stay on. `embedded_json`, `leading_prose`,
    /// and `wrap_scalar` stay off.
    pub options: RepairOptions,
}

impl<'a> RepairRequest<'a> {
    /// One tool call. `schema` is `None` when the host has no schema.
    /// Path, alias, and truncation repairs stay on. `embedded_json`,
    /// `leading_prose`, and `wrap_scalar` stay off until
    /// [`RepairRequest::with_options`] sets them.
    pub fn new(tool_name: &'a str, raw: &'a str, schema: Option<&'a Value>) -> Self {
        Self {
            tool_name,
            raw,
            schema,
            options: RepairOptions::default(),
        }
    }

    /// Replace the repair switches. Other fields stay as they are.
    pub fn with_options(mut self, options: RepairOptions) -> Self {
        self.options = options;
        self
    }
}

/// A value the host can execute, with every rewrite that produced it.
///
/// A later release can add a field. A pattern outside this crate needs `..`.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct Repaired {
    pub value: Value,
    pub rewrites: Vec<Rewrite>,
}

/// Repair refused. [`RepairError::Ambiguous`] is not a guess.
///
/// Match this with a wildcard arm. A later release can add a variant.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum RepairError {
    #[error("{0}")]
    Unfixable(String),
    #[error("{0}")]
    Ambiguous(String),
}

/// Syntax repair only. Empty input and garbage stay [`RepairOutcome::Unfixable`].
///
/// A repeated XML parameter name is [`RepairOutcome::Ambiguous`].
/// A later attribute on `<parameter="name">` is not part of the name, and a
/// `>` inside its quotes does not end the tag. `name=path` with no quotes is
/// the name `path`. A sentence after a finished parameter list is removed,
/// same as a sentence after one object. `<parameter name="path"/>` is an
/// empty string.
/// An unescaped quote inside a string is Ambiguous too.
/// A Windows path keeps its backslashes, including one inside a sentence.
/// A final `\` in a string that is not a path is that character.
/// An escaped quote in a non-path string stays in the string when the
/// comma-then-quote or brace ambiguity says a later quote is the closer,
/// and a final backslash before `}` or before a key stays that character.
/// A `\n`, `\t`, `\r`, `\b`, or `\f` before that path, or after it when
/// the following word has no `.`, `\`, or `/`, stays that escape.
/// A relative path keeps them too, including `src\notes.txt`, `.\notes.txt`,
/// `..\temp\a.txt`, and `\notes.txt`.
/// Non-ASCII whitespace inside an unquoted path stays in the path.
/// U+3000 does not become U+0020.
/// A JSON escape after a one-letter label, such as `Q:\n` or `Q:\n\n`, stays that escape when the token has no later `.`, `\`, or `/`.
/// An unquoted drive path is one string. A drive path or a `scheme://`
/// URL after a word stays in that value. A `{...}` inside that path
/// stays there. The `}` that closes the surrounding object is not that closer
/// when the `{` in the path has no closer of its own.
/// A missing comma between two of those paths is inserted.
/// A comma inside the filename stays when that name has no extension yet.
/// A semicolon between filename characters stays.
/// A caret in the filename stays, including a quoted drive path and a
/// quoted UNC path, so a later `\n`, `\t`, `\b`, `\f`, `\r`, or `\u`
/// stays text. A caret immediately after a root `\n`, `\t`, `\b`, `\f`, or
/// `\r` stays in the file name too. `Q:\nWhat` stays a newline.
/// `\n` inside `"""` is a newline.
/// `<`, `>`, a backtick, `|`, an en dash, an em dash, a middle dot, an
/// ellipsis, a euro sign, a yen sign, and an ideographic space stay in a
/// drive or UNC path, so a later `\n` stays text. A UNC path keeps both
/// leading backslashes when the name contains `|`.
/// `{n: 1^2}` stays unfixable.
/// `//` or `/*` after a port or a path digit stays in that path.
/// `{n: 12 // note}` is still a comment. `//` and `/*` inside a
/// `"""` or `'''` triple-quoted string stay. `0x10` and `1_000` inside an
/// unquoted path stay. A bare `0x10` still becomes 16. A string property
/// keeps `0x10` as text, and an integer property still becomes 16.
/// A sentence after one object or array is removed, as in `{"a": 1}`
/// followed by `Done.`. A label with a colon after a finished object is
/// removed. One trailing path after a finished object is removed, including
/// a relative path, a root path, a UNC path, a drive path, and a filename
/// with one dot. `www.example.com` is not that path. A trailing filename
/// that equals a string already in the object is removed, which is the same
/// result as any other one-dot filename. A JSON array of one string, written
/// with brackets, drops a following sentence when that string contains a dot.
/// `[TODO] fix it` stays unfixable. A single-quoted string is not that
/// sentence. A word with no dot, such as `Makefile`, is still removed.
/// The same sentence before the value, as in
/// `Here is the call: {"a": 1}`, stays unfixable. A markdown fence that
/// starts the input is unwrapped when the only text after it is empty,
/// a comment, or a sentence. A second JSON value after that fence stays
/// unfixable. A word before that fence stays unfixable.
/// A `<tool_call>` tag around the value stays unfixable. A second JSON value
/// stays unfixable. [`repair_json_with`] can take one object or array after
/// that prose or tag. Two JSON values are still not guessed. A string or a
/// number beside that tag is a second value too. An extra `}`
/// or `]` stays unfixable. A missing inner closer is
/// inserted when the outer closer is present. A number that is the last
/// character stays unfixable. Whitespace after that number closes the container.
pub fn repair_json(raw: &str) -> RepairOutcome {
    repair_json_with(raw, RepairOptions::default())
}

/// [`repair_json`] with [`RepairOptions`].
///
/// `leading_prose` extracts one object or array after a prefix, a word
/// before a fence, or a `<tool_call>` tag. It stays off in [`repair_json`].
/// Two JSON values stay unfixable or ambiguous.
pub fn repair_json_with(raw: &str, options: RepairOptions) -> RepairOutcome {
    match salvage_value(raw, options) {
        Ok((value, repairs)) if repairs.is_empty() => RepairOutcome::Valid(value),
        Ok((value, repairs)) => RepairOutcome::Repaired { value, repairs },
        Err(RepairError::Unfixable(reason)) => RepairOutcome::Unfixable(reason),
        Err(RepairError::Ambiguous(reason)) => RepairOutcome::Ambiguous(reason),
    }
}

/// A look at a tool-call argument that may still be streaming.
///
/// `complete` is true only when `raw` is already one JSON value.
/// A preview with `complete: false` must not be passed to a tool.
/// [`repair_json`] is unchanged and still refuses an unclosed value.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct ArgumentPreview {
    /// JSON read from the text. Absent when no value could be read.
    pub value: Option<Value>,
    /// True only when the text is already one complete JSON value.
    pub complete: bool,
}

/// Preview a tool-call argument while tokens are still arriving.
///
/// An unclosed value is not repaired. [`repair_json`] still returns
/// [`RepairOutcome::Unfixable`] for `[1, 2, 3`. The preview may show
/// `[1, 2, 3]` with `complete: false`. That partial value must not be
/// passed to a tool. An unclosed string has no value and does not panic.
/// A complete string keeps a Windows separator that [`repair_json`] would keep.
/// A number that is the last character is included in that partial value.
/// [`repair_json`] still returns [`RepairOutcome::Unfixable`] for that text.
/// JSON whitespace still counts as complete. A no-break space around
/// the value does not. Two different values for one key leave the
/// preview value absent, including when the object is still truncated
/// or trailing prose follows it. That preview is not complete.
pub fn preview_args(raw: &str) -> ArgumentPreview {
    let passed = syntax::pass_string_backslashes(raw);
    if let Some(preview) = parsed_preview(&passed.text, true) {
        return preview;
    }
    // `trim` also drops U+00A0. That text is not JSON yet.
    let trimmed = passed.text.trim();
    if trimmed != passed.text
        && let Some(preview) = parsed_preview(trimmed, false)
    {
        return preview;
    }
    let padded = format!("{}\n", passed.text.trim_end());
    if let Some(closed) = salvage::close_truncated(&padded) {
        let text = closed.text.trim();
        if let Some(preview) = parsed_preview(text, false) {
            return preview;
        }
        if let Ok(staged) = syntax::apply_stages(&closed.text, true)
            && let Some(preview) = parsed_preview(&staged.text, false)
        {
            return preview;
        }
    }
    ArgumentPreview {
        value: None,
        complete: false,
    }
}

fn parsed_preview(text: &str, complete: bool) -> Option<ArgumentPreview> {
    let Ok(value) = serde_json::from_str::<Value>(text) else {
        return None;
    };
    // Closing the stack can make duplicate keys look like JSON.
    // serde_json keeps the last one. Disagreeing values stay absent.
    if matches!(
        syntax::duplicate_key_notes(text),
        Err(RepairError::Ambiguous(_))
    ) {
        return Some(ArgumentPreview {
            value: None,
            complete: false,
        });
    }
    Some(ArgumentPreview {
        value: Some(value),
        complete,
    })
}

fn salvage_value(raw: &str, options: RepairOptions) -> Result<(Value, Vec<Rewrite>), RepairError> {
    let (raw, mut prefix) = match without_edge_unicode_whitespace(raw) {
        Some(rest) => (
            rest,
            vec![note(RewriteKind::Syntax, "stripped surrounding whitespace")],
        ),
        None => (raw, Vec::new()),
    };
    let raw = match without_leading_bom(raw) {
        Some(rest) => {
            prefix.push(note(RewriteKind::Syntax, "stripped leading BOM"));
            rest
        }
        None => raw,
    };
    // `{"path":"C:\temp"}` is valid JSON and the value contains a tab.
    // Restore the path backslash before that parse counts as Valid.
    // A host can leave that escape in place and still run the other passes.
    let passed = if options.path_backslashes {
        syntax::pass_string_backslashes(raw)
    } else {
        syntax::BackslashPass {
            text: raw.to_string(),
            repairs: Vec::new(),
        }
    };
    prefix.extend(passed.repairs);
    let current = passed.text;
    if let Ok(value) = serde_json::from_str(&current) {
        return with_unique_keys(&current, value, prefix);
    }

    let mut body = current.clone();
    if let Some(inner) = salvage::unwrap_fence(&current) {
        prefix.push(note(RewriteKind::Fence, "unwrapped markdown fence"));
        body = inner;
        if let Ok(value) = serde_json::from_str(&body) {
            return with_unique_keys(&body, value, prefix);
        }
    }

    // The backslash pass already ran. Stages, prose, and truncation stay on
    // this path so a leading BOM does not skip or repeat them.
    let staged = syntax::apply_stages(&body, options.path_backslashes)?;
    let parse_error = match serde_json::from_str::<Value>(&staged.text) {
        Ok(value) => {
            prefix.extend(staged.repairs);
            return with_unique_keys(&staged.text, value, prefix);
        }
        Err(err) => err,
    };

    if let Some(trimmed) = salvage::without_trailing_prose(&staged.text)
        && let Ok(value) = serde_json::from_str::<Value>(&trimmed)
    {
        prefix.extend(staged.repairs);
        prefix.push(note(RewriteKind::Syntax, "removed trailing prose"));
        return with_unique_keys(&trimmed, value, prefix);
    }

    if options.truncation
        && let Some(closed) = salvage::close_truncated(&staged.text)
    {
        if let Ok(value) = serde_json::from_str::<Value>(&closed.text) {
            prefix.extend(staged.repairs);
            prefix.push(note(RewriteKind::ClosedTruncation, "closed truncated json"));
            if closed.dropped_prose {
                prefix.push(note(RewriteKind::Syntax, "removed trailing prose"));
            }
            return with_unique_keys(&closed.text, value, prefix);
        }
        if let Some(trimmed) = salvage::without_trailing_prose(&closed.text)
            && let Ok(value) = serde_json::from_str::<Value>(&trimmed)
        {
            prefix.extend(staged.repairs);
            prefix.push(note(RewriteKind::ClosedTruncation, "closed truncated json"));
            prefix.push(note(RewriteKind::Syntax, "removed trailing prose"));
            return with_unique_keys(&trimmed, value, prefix);
        }
    }

    match salvage::xml_parameters(&body, options)? {
        Some((value, more)) => {
            prefix.extend(more);
            prefix.push(note(RewriteKind::XmlParameters, "read xml parameters"));
            Ok((value, prefix))
        }
        None => {
            if options.leading_prose
                && let Some(slice) = salvage::isolate_leading_value(&current)?
            {
                let mut quiet = options;
                quiet.leading_prose = false;
                let (value, repairs) = salvage_value(&slice, quiet)?;
                prefix.push(note(RewriteKind::Syntax, "removed leading prose"));
                prefix.extend(repairs);
                return Ok((value, prefix));
            }
            Err(RepairError::Unfixable(format!(
                "parse failed after all repairs: {parse_error}"
            )))
        }
    }
}

/// Non-ASCII whitespace around the document, such as U+00A0.
/// ASCII whitespace is left in place so a valid document stays Valid.
/// Non-ASCII whitespace inside an unquoted path stays in the path.
/// U+3000 does not become U+0020.
fn without_edge_unicode_whitespace(raw: &str) -> Option<&str> {
    let mut start = 0;
    let mut end = raw.len();
    let mut saw_non_ascii = false;
    for (idx, ch) in raw.char_indices() {
        if !ch.is_whitespace() {
            break;
        }
        if !ch.is_ascii_whitespace() {
            saw_non_ascii = true;
        }
        start = idx + ch.len_utf8();
    }
    for (idx, ch) in raw.char_indices().rev() {
        if idx < start || !ch.is_whitespace() {
            break;
        }
        if !ch.is_ascii_whitespace() {
            saw_non_ascii = true;
        }
        end = idx;
    }
    if !saw_non_ascii {
        return None;
    }
    Some(&raw[start..end])
}

/// BOM after ASCII whitespace, before the JSON text.
fn without_leading_bom(raw: &str) -> Option<&str> {
    let rest = raw.trim_start_matches(|ch: char| ch.is_ascii_whitespace());
    rest.strip_prefix('\u{feff}')
}

fn with_unique_keys(
    text: &str,
    value: Value,
    mut repairs: Vec<Rewrite>,
) -> Result<(Value, Vec<Rewrite>), RepairError> {
    for detail in syntax::duplicate_key_notes(text)? {
        repairs.push(note(RewriteKind::Syntax, &detail));
    }
    Ok((value, repairs))
}

fn note(kind: RewriteKind, detail: &str) -> Rewrite {
    Rewrite {
        kind,
        detail: detail.to_string(),
        pointer: None,
    }
}

fn is_blank_input(raw: &str) -> bool {
    raw.trim_matches(|ch: char| ch.is_whitespace() || ch == '\u{feff}')
        .is_empty()
}

fn schema_types(schema: &Value) -> Vec<&str> {
    fn names(type_value: &Value) -> Vec<&str> {
        if let Some(kind) = type_value.as_str() {
            return vec![kind];
        }
        type_value
            .as_array()
            .map(|items| items.iter().filter_map(Value::as_str).collect())
            .unwrap_or_default()
    }
    // A tool wrapper unwraps here. A schema that already has properties
    // or a type does not, so a nested parameters key cannot change blank input.
    let schema = schema::schema_view(schema);
    if let Some(type_value) = schema.get("type") {
        return names(type_value);
    }
    Vec::new()
}

/// Blank tool arguments are an empty object or an empty array.
/// A string, number, or boolean is not invented. A union of object and
/// array is not guessed.
fn blank_value(schema: Option<&Value>) -> Result<Value, RepairError> {
    let Some(schema) = schema else {
        return Ok(Value::Object(serde_json::Map::new()));
    };
    let owned = schema::schema_with_local_refs(schema)?;
    let types = schema_types(&owned);
    if types.is_empty() {
        return Ok(Value::Object(serde_json::Map::new()));
    }
    let object = types.contains(&"object");
    let array = types.contains(&"array");
    match (object, array) {
        (true, false) => Ok(Value::Object(serde_json::Map::new())),
        (false, true) => Ok(Value::Array(Vec::new())),
        (true, true) => Err(RepairError::Ambiguous(
            "blank input matches both an object and an array".into(),
        )),
        (false, false) if types.iter().all(|ty| *ty == "null") => Ok(Value::Null),
        (false, false) => Err(RepairError::Unfixable(
            "blank input does not match the schema type".into(),
        )),
    }
}

/// Parse `raw`, then apply [`normalize`] when a schema is present.
///
/// `Ok` means this crate produced JSON. It does not mean the schema accepts
/// that JSON. A value that already fails `required`, or an
/// unresolved `$ref`, stays in place when nothing was rewritten. `format`
/// and the content keywords are checked when the schema type includes
/// `string`, and `int64` is checked on an integer. A format this crate does
/// not know stays `format was not evaluated`. A `pattern`
/// mismatch is an error. The host still
/// validates before it runs a tool.
///
/// When the schema property is type string, and not also a number, integer,
/// or boolean, the rest of the value up to the next key is that string,
/// including quotes and `&&`. A leading number or literal stays a JSON
/// value only when it is the whole value, and `0x` with no hex digit is
/// text on a string property.
///
/// The next key is a property of that object, or an exact `x-aliases` name
/// of one. A colon that is not one of those keys stays in the phrase,
/// including after a finished number or literal. A drive and `scheme://`
/// stay in the phrase.
///
/// The same phrase applies to a string property nested under an object
/// property, an array `items` schema, or a `prefixItems` position. Inside
/// an array item, a comma or `]` ends the item, and a `word:` stays in the
/// item. `oneOf`, `anyOf`, `allOf`, `if`, `then`, `else`, and a root array
/// schema do not.
///
/// A `'` after an alphanumeric does not open a quote. A `'` followed by a
/// letter or digit does not close one.
///
/// A comment the syntax pass would remove at a token boundary is removed
/// before the phrase is quoted. A typed phrase loses a token-boundary
/// comment that the old order kept.
///
/// A string property named `path`, `file`, `file_path`, `filepath`, or
/// `path_name` keeps a Windows separator. Another string property keeps a
/// one-letter label escape such as `Q:\nWhat`. A decoded newline in a UNC
/// path or a relative path is put back the same way. A newline in text that
/// is not one of those paths stays a newline.
///
/// A JSON boolean schema `true` returns the value unchanged. `false` is an
/// error. A string is not parsed again when the schema asks for an object or
/// an array, unless [`RepairOptions::embedded_json`] is set. That parse runs
/// once. A string that is not JSON stays a string. A local `#/$defs` or
/// `#/definitions` ref is resolved, including a `$dynamicRef` with that
/// pointer. A ref already being expanded stays `$ref`, so a cycle is not
/// copied. Copying more than 32 local ref targets is an error. A checkable
/// sibling, such as `maximum`, is applied to the inlined target. A remote
/// `$ref` or `$dynamicRef` is an error (`remote ref was not evaluated`)
/// and is not fetched. An unresolved local ref does not block a sibling
/// keyword this crate can check. A closed object does not drop a key an
/// unresolved `$ref` or `$dynamicRef` might name.
///
/// Blank input is `{}`, `[]`, or null, matching the schema type.
///
/// [`RepairRequest::new`] keeps path backslashes, alias renames, and
/// truncation closing on. [`RepairRequest::with_options`] turns one of
/// those families off. The other repairs still run. `embedded_json` stays
/// off until it is set.
///
/// An OpenAI tool (`function.parameters` or `type: function` with
/// `parameters`), an Anthropic `input_schema`, or an MCP `inputSchema`
/// is the JSON Schema. A `required` list beside `parameters` names those
/// parameters. The object under `parameters` stays the schema when the
/// outer object has no `type`, `properties`, or other schema keyword.
/// A tool shape with no object schema is unfixable.
/// Any other object is still the schema itself.
/// The typed phrase pass and the integer `s` suffix use that same
/// unwrapped object, after local refs are inlined.
///
/// ```
/// use argmend::{repair_args, RepairRequest};
/// use serde_json::json;
///
/// let schema = json!({
///     "type": "object",
///     "properties": {"path": {"type": "string"}},
///     "required": ["path"]
/// });
/// let repaired = repair_args(&RepairRequest::new("read", "{}", Some(&schema)))
/// .expect("missing required is still repairable");
/// assert_eq!(repaired.value, json!({}));
/// ```
pub fn repair_args(request: &RepairRequest<'_>) -> Result<Repaired, RepairError> {
    if is_blank_input(request.raw) {
        let value = blank_value(request.schema).map_err(|err| named(request.tool_name, err))?;
        let detail = match &value {
            Value::Array(_) => "empty input is []",
            Value::Null => "empty input is null",
            _ => "empty input is {}",
        };
        let mut repaired = Repaired {
            value,
            rewrites: vec![Rewrite {
                kind: RewriteKind::Empty,
                detail: detail.into(),
                pointer: None,
            }],
        };
        if let Some(schema) = request.schema {
            let normalized = schema::normalize_with(&repaired.value, schema, request.options)
                .map_err(|err| named(request.tool_name, err))?;
            repaired.value = normalized.value;
            repaired.rewrites.extend(normalized.rewrites);
        }
        return Ok(repaired);
    }

    let resolved = match request.schema {
        Some(schema) => Some(
            schema::schema_with_local_refs(schema).map_err(|err| named(request.tool_name, err))?,
        ),
        None => None,
    };
    let (source, stripped_comments) = if request.schema.is_some() {
        let cleaned = syntax::strip_json_comments(request.raw);
        let changed = cleaned != request.raw;
        (cleaned, changed)
    } else {
        (request.raw.to_string(), false)
    };
    let prepared = resolved
        .as_ref()
        .map(|schema| syntax::prepare_typed_values(&source, schema));
    let raw = prepared.as_deref().unwrap_or(source.as_str());
    let (value, mut rewrites) = match salvage_value(raw, request.options) {
        Ok(parsed) => parsed,
        Err(err) => return Err(named(request.tool_name, err)),
    };
    if stripped_comments {
        rewrites.insert(
            0,
            Rewrite {
                kind: RewriteKind::Syntax,
                detail: "stripped comments".into(),
                pointer: None,
            },
        );
    }
    if let Some(schema) = request.schema {
        let normalized = schema::normalize_with(&value, schema, request.options)
            .map_err(|err| named(request.tool_name, err))?;
        rewrites.extend(normalized.rewrites);
        return Ok(Repaired {
            value: normalized.value,
            rewrites,
        });
    }
    Ok(Repaired { value, rewrites })
}

fn named(tool_name: &str, err: RepairError) -> RepairError {
    if tool_name.is_empty() {
        return err;
    }
    let reason = err.to_string();
    let text = format!("tool '{tool_name}': {reason}");
    match err {
        RepairError::Unfixable(_) => RepairError::Unfixable(text),
        RepairError::Ambiguous(_) => RepairError::Ambiguous(text),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn unclosed_fence_unwraps_when_the_body_is_json() {
        let raw = "```json\n{file: \"a.rs\"}";
        let repaired = repair_args(&RepairRequest {
            tool_name: "edit_file",
            raw,
            schema: None,
            options: RepairOptions::default(),
        })
        .expect("unclosed fence");
        assert_eq!(repaired.value["file"], "a.rs");
        assert!(
            repaired
                .rewrites
                .iter()
                .any(|item| item.kind == RewriteKind::Fence)
        );
        assert!(matches!(
            repair_json("```json\n{\"a\": 1} {\"b\": 2}"),
            RepairOutcome::Unfixable(_)
        ));
    }

    #[test]
    fn fence_with_trailing_comment_unwraps() {
        for raw in [
            "```json\n{\"a\": 1}\n``` # done",
            "```json\n{\"a\": 1}\n```\n// done",
        ] {
            match repair_json(raw) {
                RepairOutcome::Repaired { value, .. } => assert_eq!(value["a"], 1, "{raw:?}"),
                other => panic!("{raw:?}: {other:?}"),
            }
        }
        assert!(matches!(
            repair_json("```json\n{\"a\": 1}\n```\n{\"b\": 2}"),
            RepairOutcome::Unfixable(_)
        ));
    }

    #[test]
    fn leading_prose_and_tool_call_tags_stay_unfixable() {
        assert!(matches!(
            repair_json(r#"Here is the call: {"a": 1}"#),
            RepairOutcome::Unfixable(_)
        ));
        assert!(matches!(
            repair_json("Sure:\n```json\n{\"a\": 1}\n```"),
            RepairOutcome::Unfixable(_)
        ));
        assert!(matches!(
            repair_json("<tool_call>{\"a\":1}</tool_call>"),
            RepairOutcome::Unfixable(_)
        ));
        assert!(matches!(
            repair_json_with(r#"Here is the call: {"a": 1}"#, RepairOptions::new()),
            RepairOutcome::Unfixable(_)
        ));
        let mut options = RepairOptions::new();
        options.leading_prose = true;
        for raw in [
            r#"Here is the call: {"a": 1}"#,
            "Sure:\n```json\n{\"a\": 1}\n```",
            "<tool_call>{\"a\":1}</tool_call>",
        ] {
            match repair_json_with(raw, options) {
                RepairOutcome::Repaired { value, repairs } => {
                    assert_eq!(value["a"], 1, "{raw:?}");
                    assert!(
                        repairs
                            .iter()
                            .any(|item| item.detail.contains("leading prose")),
                        "{raw:?} {repairs:?}"
                    );
                }
                other => panic!("{raw:?}: {other:?}"),
            }
        }
        assert!(matches!(
            repair_json_with(r#"Here {"a":1} {"b":2}"#, options),
            RepairOutcome::Unfixable(_) | RepairOutcome::Ambiguous(_)
        ));
        match repair_json("{\"a\": 1}\nDone.") {
            RepairOutcome::Repaired { value, repairs } => {
                assert_eq!(value["a"], 1);
                assert!(
                    repairs
                        .iter()
                        .any(|item| item.detail.contains("trailing prose")),
                    "{repairs:?}"
                );
            }
            other => panic!("trailing Done. -> {other:?}"),
        }
    }

    #[test]
    fn preview_shows_an_unclosed_array_without_repairing_it() {
        let raw = "[1, 2, 3";
        assert!(matches!(repair_json(raw), RepairOutcome::Unfixable(_)));
        let preview = preview_args(raw);
        assert!(!preview.complete);
        assert_eq!(preview.value, Some(json!([1, 2, 3])));

        let done = preview_args("[1, 2, 3]");
        assert!(done.complete);
        assert_eq!(done.value, Some(json!([1, 2, 3])));

        let open_string = preview_args("\"hello");
        assert!(!open_string.complete);
        assert!(open_string.value.is_none());

        let spaced = preview_args("\n[1, 2, 3]\n");
        assert!(spaced.complete);
        assert_eq!(spaced.value, Some(json!([1, 2, 3])));

        let nbsp = preview_args("\u{00a0}{\"a\":1}");
        assert!(!nbsp.complete, "{nbsp:?}");
        assert_eq!(nbsp.value, Some(json!({"a": 1})));

        let cut = "{path: \"a.rs\", line: 12";
        assert!(matches!(repair_json(cut), RepairOutcome::Unfixable(_)));
        let partial = preview_args(cut);
        assert!(!partial.complete, "{partial:?}");
        assert_eq!(partial.value, Some(json!({"path": "a.rs", "line": 12})));

        let spaced = "{path: \"a.rs\", line: 12 ";
        assert!(matches!(
            repair_json(spaced),
            RepairOutcome::Repaired { .. } | RepairOutcome::Valid(_)
        ));
    }

    #[test]
    fn trailing_prose_after_one_json_value_is_removed() {
        match repair_json("{\"a\": 1}\nHope this helps") {
            RepairOutcome::Repaired { value, repairs } => {
                assert_eq!(value["a"], 1);
                assert!(
                    repairs
                        .iter()
                        .any(|item| item.detail.contains("trailing prose"))
                );
            }
            other => panic!("expected Repaired, got {other:?}"),
        }
        match repair_json("{a: 1}\nThanks") {
            RepairOutcome::Repaired { value, .. } => assert_eq!(value["a"], 1),
            other => panic!("expected Repaired, got {other:?}"),
        }
        match repair_json("```json\n{\"a\": 1}\n```\nThanks") {
            RepairOutcome::Repaired { value, repairs } => {
                assert_eq!(value["a"], 1);
                assert!(repairs.iter().any(|item| item.kind == RewriteKind::Fence));
            }
            other => panic!("expected Repaired, got {other:?}"),
        }
        match repair_json("```json\n{\"a\": 1}\n```\nLet me know if you need more.") {
            RepairOutcome::Repaired { value, .. } => assert_eq!(value["a"], 1),
            other => panic!("expected Repaired, got {other:?}"),
        }
        match repair_json("```json\n{a: 1}\n```\nThanks") {
            RepairOutcome::Repaired { value, repairs } => {
                assert_eq!(value["a"], 1);
                assert!(repairs.iter().any(|item| item.kind == RewriteKind::Fence));
            }
            other => panic!("expected Repaired, got {other:?}"),
        }
        match repair_json("[1, 2]\nThanks") {
            RepairOutcome::Repaired { value, .. } => {
                assert_eq!(value, json!([1, 2]));
            }
            other => panic!("expected Repaired, got {other:?}"),
        }
        assert!(
            matches!(
                repair_json("[\"hello\"] Done."),
                RepairOutcome::Unfixable(_)
            ),
            "a one-element string array keeps the tail"
        );
        match repair_json("{\"a\": 1} Makefile") {
            RepairOutcome::Repaired { value, .. } => assert_eq!(value["a"], 1),
            other => panic!("a word with no dot is prose -> {other:?}"),
        }
        assert!(matches!(
            repair_json("{\"a\":1}{\"b\":2}"),
            RepairOutcome::Unfixable(_)
        ));
        assert!(matches!(
            repair_json("[1, 2][3]"),
            RepairOutcome::Unfixable(_)
        ));
        assert!(matches!(
            repair_json("{\"a\":1}\nsee {b: 2}"),
            RepairOutcome::Unfixable(_)
        ));
        assert!(matches!(
            repair_json("{\"a\":1} b: 2"),
            RepairOutcome::Unfixable(_)
        ));
        match repair_json("{\"a\":1}\nNote: done") {
            RepairOutcome::Repaired { value, repairs } => {
                assert_eq!(value["a"], 1);
                assert!(
                    repairs
                        .iter()
                        .any(|item| item.detail == "removed trailing prose"),
                    "{repairs:?}"
                );
            }
            other => panic!("a colon label is prose -> {other:?}"),
        }
        assert!(matches!(
            repair_json("{\"a\":1} true"),
            RepairOutcome::Unfixable(_)
        ));
        assert!(matches!(
            repair_json("{\"a\":1} 2"),
            RepairOutcome::Unfixable(_)
        ));
        assert!(matches!(
            repair_json("\"hello\" world"),
            RepairOutcome::Unfixable(_)
        ));
        assert!(matches!(
            repair_json("[TODO] fix it"),
            RepairOutcome::Unfixable(_)
        ));
        assert!(matches!(
            repair_json(r#"{"a": 1}}"#),
            RepairOutcome::Unfixable(_)
        ));
        assert!(matches!(
            repair_json(r#"{"a": 1}]"#),
            RepairOutcome::Unfixable(_)
        ));
        assert!(matches!(
            repair_json(r#"{"a": 1} }"#),
            RepairOutcome::Unfixable(_)
        ));
        match repair_json(r#"{a: ["x"} Thanks"#) {
            RepairOutcome::Repaired { value, repairs } => {
                assert_eq!(value["a"][0], "x");
                assert!(
                    repairs
                        .iter()
                        .any(|item| item.kind == RewriteKind::ClosedTruncation)
                );
                assert!(
                    repairs
                        .iter()
                        .any(|item| item.detail.contains("trailing prose"))
                );
            }
            other => panic!("expected Repaired, got {other:?}"),
        }
        match repair_json(r#"{a: {"b": ["x"} Thanks"#) {
            RepairOutcome::Repaired { value, repairs } => {
                assert_eq!(value["a"]["b"][0], "x");
                assert!(
                    repairs
                        .iter()
                        .any(|item| item.kind == RewriteKind::ClosedTruncation)
                );
                assert!(
                    repairs
                        .iter()
                        .any(|item| item.detail.contains("trailing prose"))
                );
            }
            other => panic!("expected Repaired, got {other:?}"),
        }
        match repair_json(r#"{a: {"b": 1} Thanks"#) {
            RepairOutcome::Repaired { value, .. } => {
                assert_eq!(value["a"]["b"], 1);
            }
            other => panic!("expected Repaired, got {other:?}"),
        }
        assert!(matches!(
            repair_json(r#"{a: {"b": 1} true"#),
            RepairOutcome::Unfixable(_)
        ));
        assert!(matches!(
            repair_json("{\"note\": \"Hope this helps\"}"),
            RepairOutcome::Valid(_)
        ));
    }

    #[test]
    fn fence_with_jsonc_tag_unwraps() {
        let raw = "```jsonc\n{file: \"a.rs\"}\n```";
        let repaired = repair_args(&RepairRequest {
            tool_name: "edit_file",
            raw,
            schema: None,
            options: RepairOptions::default(),
        })
        .expect("jsonc");
        assert_eq!(repaired.value["file"], "a.rs");
        assert!(
            repaired
                .rewrites
                .iter()
                .any(|item| item.kind == RewriteKind::Fence)
        );
    }

    #[test]
    fn fence_with_json5_tag_unwraps() {
        for raw in [
            "```json5\n{\"a\": 1}\n```",
            "```JSON5\n{\"a\": 1}\n```",
            "```json\n{\"a\": 1}\n```",
            "```jsonc\n{\"a\": 1}\n```",
        ] {
            match repair_json(raw) {
                RepairOutcome::Repaired { value, repairs } => {
                    assert_eq!(value["a"], 1, "{raw:?}");
                    assert!(
                        repairs.iter().any(|item| {
                            item.kind == RewriteKind::Fence
                                && item.detail == "unwrapped markdown fence"
                        }),
                        "{raw:?}: {repairs:?}"
                    );
                }
                other => panic!("{raw:?}: {other:?}"),
            }
        }
        assert!(matches!(
            repair_json("```json5foo\n{\"a\": 1}\n```"),
            RepairOutcome::Unfixable(_)
        ));
    }

    #[test]
    fn fence_with_a_spaced_tag_unwraps() {
        for raw in [
            "``` json\n{\"a\": 1}\n```",
            "``` json5\n{\"a\": 1}\n```",
            "``` JSON\n{\"a\": 1}\n```",
            "```\tjsonc\n{\"a\": 1}\n```",
            "```json\n{\"a\": 1}\n```",
            "```\n{\"a\": 1}\n```",
        ] {
            match repair_json(raw) {
                RepairOutcome::Repaired { value, repairs } => {
                    assert_eq!(value["a"], 1, "{raw:?}");
                    assert!(
                        repairs.iter().any(|item| {
                            item.kind == RewriteKind::Fence
                                && item.detail.contains("unwrapped markdown fence")
                        }),
                        "{raw:?}: {repairs:?}"
                    );
                }
                other => panic!("{raw:?}: {other:?}"),
            }
        }
        assert!(matches!(
            repair_json("``` json5foo\n{\"a\": 1}\n```"),
            RepairOutcome::Unfixable(_)
        ));
        assert!(matches!(
            repair_json("``` hello\n{\"a\": 1}\n```"),
            RepairOutcome::Unfixable(_)
        ));
    }

    #[test]
    fn fence_then_bare_key() {
        let raw = "```json\n{file: \"a.rs\"}\n```";
        match repair_json(raw) {
            RepairOutcome::Repaired { value, repairs } => {
                assert_eq!(value["file"], "a.rs");
                assert!(
                    repairs.iter().any(|item| item.kind == RewriteKind::Fence),
                    "{repairs:?}"
                );
            }
            other => panic!("expected Repaired, got {other:?}"),
        }
    }

    #[test]
    fn truncated_object_closes() {
        match repair_json(r#"{"file": "a.rs""#) {
            RepairOutcome::Repaired { value, repairs } => {
                assert_eq!(value["file"], "a.rs");
                assert!(
                    repairs
                        .iter()
                        .any(|item| item.kind == RewriteKind::ClosedTruncation)
                );
            }
            other => panic!("expected Repaired, got {other:?}"),
        }
    }

    #[test]
    fn missing_inner_closer_is_inserted_before_the_outer_one() {
        match repair_json(r#"{a: ["x"}"#) {
            RepairOutcome::Repaired { value, repairs } => {
                assert_eq!(value["a"][0], "x");
                assert!(
                    repairs
                        .iter()
                        .any(|item| item.kind == RewriteKind::ClosedTruncation)
                );
            }
            other => panic!("expected Repaired, got {other:?}"),
        }
        match repair_json(r#"{a: [1, 2, 3}"#) {
            RepairOutcome::Repaired { value, .. } => {
                assert_eq!(value["a"], json!([1, 2, 3]));
            }
            other => panic!("expected Repaired, got {other:?}"),
        }
        match repair_json(r#"{a: [["x"}"#) {
            RepairOutcome::Repaired { value, .. } => {
                assert_eq!(value["a"][0][0], "x");
            }
            other => panic!("expected Repaired, got {other:?}"),
        }
        assert!(matches!(
            repair_json("{a: [1, 2, 3"),
            RepairOutcome::Unfixable(_)
        ));
        assert!(matches!(
            repair_json(r#"[1, "x"}"#),
            RepairOutcome::Unfixable(_)
        ));
        assert!(matches!(
            repair_json(r#"{"a": [1, "x"}}"#),
            RepairOutcome::Unfixable(_)
        ));
    }

    #[test]
    fn open_string_stays_unfixable() {
        assert!(matches!(
            repair_json("{\"path\": \"src/mai"),
            RepairOutcome::Unfixable(_)
        ));
    }

    #[test]
    fn missing_value_stays_unfixable() {
        assert!(matches!(
            repair_json(r#"{"file":"#),
            RepairOutcome::Unfixable(_)
        ));
    }

    #[test]
    fn xml_bare_scalars_stay_strings() {
        let truth = repair_json(r#"<parameter name="file">true</parameter>"#);
        let number = repair_json(r#"<parameter name="file">1</parameter>"#);
        match (truth, number) {
            (
                RepairOutcome::Repaired { value: left, .. },
                RepairOutcome::Repaired { value: right, .. },
            ) => {
                assert_eq!(left["file"], "true");
                assert_eq!(right["file"], "1");
            }
            other => panic!("expected both repaired, got {other:?}"),
        }
    }

    #[test]
    fn xml_containers_still_parse() {
        let raw = r#"<parameter name="meta">{"ok":true}</parameter><parameter name="items">[1]</parameter><parameter name="note">"quoted"</parameter>"#;
        match repair_json(raw) {
            RepairOutcome::Repaired { value, .. } => {
                assert_eq!(value["meta"]["ok"], true);
                assert_eq!(value["items"][0], 1);
                assert_eq!(value["note"], "quoted");
            }
            other => panic!("expected Repaired, got {other:?}"),
        }
    }

    #[test]
    fn xml_boolean_string_coerces_when_the_schema_says_boolean() {
        let schema = json!({"type": "object", "properties": {"force": {"type": "boolean"}}});
        let repaired = repair_args(&RepairRequest {
            tool_name: "edit_file",
            raw: r#"<parameter name="force">true</parameter>"#,
            schema: Some(&schema),
            options: RepairOptions::default(),
        })
        .expect("schema coerce");
        assert_eq!(repaired.value["force"], true);
    }

    #[test]
    fn xml_parameter_forms() {
        let named = repair_json(r#"<parameter name="dirPath">src</parameter>"#);
        let equals = repair_json(r#"<parameter=dirPath>src</parameter>"#);
        match (named, equals) {
            (
                RepairOutcome::Repaired { value: left, .. },
                RepairOutcome::Repaired { value: right, .. },
            ) => {
                assert_eq!(left["dirPath"], "src");
                assert_eq!(right["dirPath"], "src");
            }
            other => panic!("expected both repaired, got {other:?}"),
        }
        match repair_json(r#"<parameter name=path>src</parameter>"#) {
            RepairOutcome::Repaired { value, .. } => {
                assert_eq!(value["path"], "src", "{value}");
            }
            other => panic!("unquoted name -> {other:?}"),
        }
    }

    #[test]
    fn a_sentence_after_xml_parameters_is_prose() {
        match repair_json(r#"<parameter name="path">src</parameter> thanks"#) {
            RepairOutcome::Repaired { value, repairs } => {
                assert_eq!(value["path"], "src", "{value}");
                assert!(
                    repairs
                        .iter()
                        .any(|item| item.detail == "removed trailing prose"),
                    "{repairs:?}"
                );
            }
            other => panic!("sentence after parameters -> {other:?}"),
        }
        match repair_json(
            r#"<parameter name="a">1</parameter> and <parameter name="b">2</parameter>"#,
        ) {
            RepairOutcome::Unfixable(reason) => {
                assert!(
                    reason.contains("trailing text after xml parameters"),
                    "{reason}"
                );
            }
            other => panic!("text between tags -> {other:?}"),
        }
    }

    #[test]
    fn a_self_closing_parameter_is_an_empty_string() {
        for raw in [r#"<parameter name="path"/>"#, r#"<parameter="path"/>"#] {
            match repair_json(raw) {
                RepairOutcome::Repaired { value, .. } => {
                    assert_eq!(value["path"], "", "{raw} -> {value}");
                }
                other => panic!("{raw} -> {other:?}"),
            }
        }
        match repair_json(r#"<parameter name="path">src"#) {
            RepairOutcome::Unfixable(reason) => {
                assert!(reason.contains("not closed"), "{reason}");
            }
            other => panic!("missing closer -> {other:?}"),
        }
    }

    #[test]
    fn xml_name_attribute_keeps_a_later_greater_than() {
        match repair_json(r#"<parameter name="path" note="a>b">hello</parameter>"#) {
            RepairOutcome::Repaired { value, .. } => {
                assert_eq!(value["path"], "hello", "{value}");
            }
            other => panic!("greater-than in a later attribute -> {other:?}"),
        }
        match repair_json(r#"<parameter name="path" note="x">hello</parameter>"#) {
            RepairOutcome::Repaired { value, .. } => {
                assert_eq!(value["path"], "hello", "{value}");
            }
            other => panic!("extra attribute -> {other:?}"),
        }
        match repair_json(r#"<parameter name="path">a>b</parameter>"#) {
            RepairOutcome::Repaired { value, .. } => {
                assert_eq!(value["path"], "a>b", "{value}");
            }
            other => panic!("greater-than in the body -> {other:?}"),
        }
        for raw in [
            r#"<parameter="path" note="ab">hello</parameter>"#,
            r#"<parameter="path" note="a>b">hello</parameter>"#,
        ] {
            match repair_json(raw) {
                RepairOutcome::Repaired { value, .. } => {
                    assert_eq!(value["path"], "hello", "{raw} -> {value}");
                }
                other => panic!("{raw} -> {other:?}"),
            }
        }
        match repair_json("<parameter name='path' note='a>b'>hello</parameter>") {
            RepairOutcome::Repaired { value, .. } => {
                assert_eq!(value["path"], "hello", "{value}");
            }
            other => panic!("single-quoted attribute -> {other:?}"),
        }
        match repair_json(
            r#"<parameter name="path" note="a>b">hello</parameter><parameter name="n">1</parameter>"#,
        ) {
            RepairOutcome::Repaired { value, .. } => {
                assert_eq!(value["path"], "hello", "{value}");
                assert_eq!(value["n"], "1", "{value}");
            }
            other => panic!("second parameter after a quoted greater-than -> {other:?}"),
        }
        match repair_json(r#"<parameter name="a>b">hello</parameter>"#) {
            RepairOutcome::Repaired { value, .. } => {
                assert_eq!(value["a>b"], "hello", "{value}");
            }
            other => panic!("greater-than inside the name -> {other:?}"),
        }
        assert!(
            matches!(
                repair_json(r#"<parameter name="path" note="ab>hello</parameter>"#),
                RepairOutcome::Unfixable(_)
            ),
            "an unclosed attribute quote does not slice the value"
        );
    }

    #[test]
    fn xml_quoted_parameter_shorthand_drops_the_quotes() {
        let double = repair_json(r#"<parameter="dirPath">src</parameter>"#);
        let single = repair_json("<parameter='dirPath'>src</parameter>");
        let bare = repair_json("<parameter=dirPath>src</parameter>");
        match (double, single, bare) {
            (
                RepairOutcome::Repaired { value: left, .. },
                RepairOutcome::Repaired { value: mid, .. },
                RepairOutcome::Repaired { value: right, .. },
            ) => {
                assert_eq!(left["dirPath"], "src", "{left}");
                assert_eq!(mid["dirPath"], "src", "{mid}");
                assert_eq!(right["dirPath"], "src", "{right}");
            }
            other => panic!("expected repaired names, got {other:?}"),
        }
        assert!(
            matches!(
                repair_json(r#"<parameter="">src</parameter>"#),
                RepairOutcome::Unfixable(_)
            ),
            "{:?}",
            repair_json(r#"<parameter="">src</parameter>"#)
        );
        match repair_json("<parameter='O'Reilly'>x</parameter>") {
            RepairOutcome::Repaired { value, .. } => {
                assert_eq!(value["O'Reilly"], "x", "{value}");
                assert!(value.get("O").is_none(), "{value}");
            }
            other => panic!("apostrophe shorthand -> {other:?}"),
        }
        assert!(
            matches!(
                repair_json("<parameter=dirPath>a</parameter><parameter=\"dirPath\">b</parameter>"),
                RepairOutcome::Ambiguous(_)
            ),
            "{:?}",
            repair_json("<parameter=dirPath>a</parameter><parameter=\"dirPath\">b</parameter>")
        );
    }

    #[test]
    fn single_quoted_xml_name_keeps_an_apostrophe() {
        let apostrophe = repair_json("<parameter name='O'Reilly'>x</parameter>");
        let quoted = repair_json(r#"<parameter name="O'Reilly">x</parameter>"#);
        match (apostrophe, quoted) {
            (
                RepairOutcome::Repaired { value: left, .. },
                RepairOutcome::Repaired { value: right, .. },
            ) => {
                assert_eq!(left["O'Reilly"], "x");
                assert!(left.get("O").is_none(), "{left}");
                assert_eq!(right["O'Reilly"], "x");
                assert_eq!(right["O'Reilly"], left["O'Reilly"]);
            }
            other => panic!("expected both repaired, got {other:?}"),
        }
        match repair_json("<parameter name='file'>a.rs</parameter>") {
            RepairOutcome::Repaired { value, .. } => {
                assert_eq!(value["file"], "a.rs");
            }
            other => panic!("expected Repaired, got {other:?}"),
        }
        match repair_json("<parameter name='L'été'>x</parameter>") {
            RepairOutcome::Repaired { value, .. } => {
                assert_eq!(value["L'été"], "x", "{value}");
            }
            other => panic!("unicode xml name -> {other:?}"),
        }
    }

    #[test]
    fn repeated_xml_parameter_is_ambiguous() {
        let raw = r#"<parameter name="file">a</parameter><parameter name="file">b</parameter>"#;
        let err = repair_args(&RepairRequest {
            tool_name: "edit_file",
            raw,
            schema: None,
            options: RepairOptions::default(),
        })
        .unwrap_err();
        assert!(matches!(err, RepairError::Ambiguous(_)), "{err:?}");
        assert!(matches!(repair_json(raw), RepairOutcome::Ambiguous(_)));
    }

    #[test]
    fn duplicate_json_key_with_different_values_is_ambiguous() {
        for raw in [
            r#"{"a":1,"a":2}"#,
            r#"{"a":1,"b":{"a":9},"a":3}"#,
            r#"[{"a":1,"a":2}]"#,
            r#"{"ü":1,"ü":2}"#,
            "{\"a\\\"b\":1,\"a\\\"b\":2}",
        ] {
            assert!(
                matches!(repair_json(raw), RepairOutcome::Ambiguous(_)),
                "{raw:?} -> {:?}",
                repair_json(raw)
            );
        }
        let err = repair_args(&RepairRequest {
            tool_name: "edit_file",
            raw: r#"{"a":1,"a":2}"#,
            schema: None,
            options: RepairOptions::default(),
        })
        .unwrap_err();
        assert!(matches!(err, RepairError::Ambiguous(_)), "{err:?}");
        match repair_json(r#"{"a":{"a":1},"b":2}"#) {
            RepairOutcome::Valid(value) => {
                assert_eq!(value["a"]["a"], 1);
                assert_eq!(value["b"], 2);
            }
            other => panic!("expected Valid, got {other:?}"),
        }
        match repair_json(r#"{"msg":"{\"a\":1,\"a\":2}"}"#) {
            RepairOutcome::Valid(value) => assert_eq!(value["msg"], r#"{"a":1,"a":2}"#),
            other => panic!("expected Valid, got {other:?}"),
        }
    }

    #[test]
    fn unescaped_quote_inside_a_string_is_ambiguous() {
        for raw in [
            r#"{"cmd": "say "hi" now"}"#,
            r#"{"a": "x", "b": "say "hi"", "c": 1}"#,
            r#"{"cmd": "say "now: 1}"#,
            r#"{"a": "x"b: 1}"#,
            r#"{"a": "x"b : 1}"#,
            r#"{"cmd": "say "hello world: 1}"#,
        ] {
            match repair_json(raw) {
                RepairOutcome::Ambiguous(reason) => {
                    assert_eq!(reason, "unescaped quote in a string");
                }
                other => panic!("{raw} -> {other:?}"),
            }
        }
        match repair_json(r#"{"cmd": "say \"hi\" now"}"#) {
            RepairOutcome::Valid(value) => assert_eq!(value["cmd"], "say \"hi\" now"),
            other => panic!("escaped quote {other:?}"),
        }
        match repair_json(r#"{"a": "x" "b": 1}"#) {
            RepairOutcome::Repaired { value, repairs } => {
                assert_eq!(value["a"], "x");
                assert_eq!(value["b"], 1);
                assert_eq!(value.as_object().expect("object").len(), 2);
                assert!(
                    repairs
                        .iter()
                        .any(|item| item.detail.contains("missing commas")),
                    "{repairs:?}"
                );
            }
            other => panic!("missing comma {other:?}"),
        }
        match repair_json("{a: 1 \"b\" 2}") {
            RepairOutcome::Repaired { value, repairs } => {
                assert_eq!(value["a"], 1);
                assert_eq!(value["b"], 2);
                assert!(
                    repairs
                        .iter()
                        .any(|item| item.detail.contains("missing colons")),
                    "{repairs:?}"
                );
                assert!(
                    repairs.iter().any(|item| item.detail.contains("bare keys")),
                    "{repairs:?}"
                );
                assert!(
                    repairs
                        .iter()
                        .any(|item| item.detail.contains("missing commas")),
                    "{repairs:?}"
                );
            }
            other => panic!("number then quoted key {other:?}"),
        }
        match repair_json("{a: 1, \"b\" 2}") {
            RepairOutcome::Repaired { value, repairs } => {
                assert_eq!(value["a"], 1);
                assert_eq!(value["b"], 2);
                assert!(
                    repairs
                        .iter()
                        .any(|item| item.detail.contains("missing colons")),
                    "{repairs:?}"
                );
                assert!(
                    repairs.iter().any(|item| item.detail.contains("bare keys")),
                    "{repairs:?}"
                );
            }
            other => panic!("comma then quoted key {other:?}"),
        }
        match repair_json(r#"{a: "x" b 1}"#) {
            RepairOutcome::Repaired { value, repairs } => {
                assert_eq!(value["a"], "x");
                assert_eq!(value["b"], 1);
                assert!(
                    repairs
                        .iter()
                        .any(|item| item.detail.contains("missing colons")),
                    "{repairs:?}"
                );
            }
            other => panic!("spaced bare key {other:?}"),
        }
        match repair_json(r#"{a: "x" b: 1}"#) {
            RepairOutcome::Repaired { value, repairs } => {
                assert_eq!(value["a"], "x");
                assert_eq!(value["b"], 1);
                assert!(
                    repairs
                        .iter()
                        .any(|item| item.detail.contains("missing commas")),
                    "{repairs:?}"
                );
            }
            other => panic!("spaced key with colon {other:?}"),
        }
        match repair_json("```json\n{\"cmd\": \"say \"hi\" now\"}\n```") {
            RepairOutcome::Ambiguous(reason) => {
                assert_eq!(reason, "unescaped quote in a string");
            }
            other => panic!("fenced {other:?}"),
        }
        let err = repair_args(&RepairRequest {
            tool_name: "say",
            raw: r#"{"cmd": "say "hi" now"}"#,
            schema: None,
            options: RepairOptions::default(),
        })
        .unwrap_err();
        assert_eq!(err.to_string(), "tool 'say': unescaped quote in a string");
    }

    #[test]
    fn duplicate_json_key_with_the_same_value_is_recorded() {
        match repair_json(r#"{"a":1,"a":1}"#) {
            RepairOutcome::Repaired { value, repairs } => {
                assert_eq!(value["a"], 1);
                assert!(
                    repairs
                        .iter()
                        .any(|rewrite| rewrite.detail == "dropped duplicate key a")
                );
            }
            other => panic!("expected Repaired, got {other:?}"),
        }
        match repair_json(r#"{a: 1, a: 1}"#) {
            RepairOutcome::Repaired { value, repairs } => {
                assert_eq!(value["a"], 1);
                assert!(
                    repairs
                        .iter()
                        .any(|rewrite| rewrite.detail.contains("bare keys"))
                );
                assert!(
                    repairs
                        .iter()
                        .any(|rewrite| rewrite.detail == "dropped duplicate key a")
                );
            }
            other => panic!("expected Repaired, got {other:?}"),
        }
        match repair_json(r#"{"a":{"x":1,"y":2},"a":{"y":2,"x":1}}"#) {
            RepairOutcome::Repaired { value, repairs } => {
                assert_eq!(value["a"]["x"], 1);
                assert_eq!(value["a"]["y"], 2);
                assert!(
                    repairs
                        .iter()
                        .any(|rewrite| rewrite.detail == "dropped duplicate key a")
                );
            }
            other => panic!("expected Repaired, got {other:?}"),
        }
        assert!(matches!(
            repair_json("{\"a\":1,\"a\":1"),
            RepairOutcome::Unfixable(_)
        ));
        match repair_json("{\"a\":true,\"a\":true") {
            RepairOutcome::Repaired { value, repairs } => {
                assert_eq!(value["a"], true);
                assert!(
                    repairs
                        .iter()
                        .any(|rewrite| rewrite.detail.contains("closed truncated"))
                );
                assert!(
                    repairs
                        .iter()
                        .any(|rewrite| rewrite.detail == "dropped duplicate key a")
                );
            }
            other => panic!("expected Repaired, got {other:?}"),
        }
    }

    #[test]
    fn trailing_text_after_xml_parameters_is_unfixable() {
        // A one-word sentence is prose. A hostname is not.
        let raw = r#"<parameter name="file">a.rs</parameter> www.example.com"#;
        assert!(matches!(repair_json(raw), RepairOutcome::Unfixable(_)));
        let between = r#"<parameter name="a">1</parameter> junk <parameter name="b">2</parameter>"#;
        assert!(matches!(repair_json(between), RepairOutcome::Unfixable(_)));
    }

    #[test]
    fn whitespace_after_xml_parameters_is_kept() {
        let raw = "<parameter name=\"file\">a.rs</parameter>\n";
        match repair_json(raw) {
            RepairOutcome::Repaired { value, .. } => assert_eq!(value["file"], "a.rs"),
            other => panic!("expected Repaired, got {other:?}"),
        }
    }

    #[test]
    fn unfixable_json_keeps_the_serde_error() {
        match repair_json("garbage") {
            RepairOutcome::Unfixable(reason) => {
                assert!(
                    reason.starts_with("parse failed after all repairs:"),
                    "{reason}"
                );
                assert!(reason.contains("expected"), "{reason}");
            }
            other => panic!("expected Unfixable, got {other:?}"),
        }
    }

    #[test]
    fn parameter_tag_inside_prose_is_not_xml() {
        let raw = "not json <parameter name=\"file\">a</parameter>";
        assert!(matches!(repair_json(raw), RepairOutcome::Unfixable(_)));
    }

    #[test]
    fn path_alias_renames_to_schema_property() {
        let schema = json!({"type": "object", "properties": {"file": {"type": "string"}}});
        let repaired = repair_args(&RepairRequest {
            tool_name: "edit_file",
            raw: r#"{"path": "a.rs"}"#,
            schema: Some(&schema),
            options: RepairOptions::default(),
        })
        .expect("alias");
        assert_eq!(repaired.value["file"], "a.rs");
        assert!(
            repaired
                .rewrites
                .iter()
                .any(|item| item.kind == RewriteKind::Alias)
        );
    }

    #[test]
    fn not_any_of_does_not_drop_an_unevaluated_key() {
        let schema = json!({
            "allOf": [{
                "properties": {
                    "a": {"not": {"anyOf": [{"type": "string"}, {"type": "integer"}]}}
                }
            }],
            "properties": {"a": {"type": "string"}},
            "type": "object",
            "unevaluatedProperties": false
        });
        let err = normalize(&json!({"a": "1", "n": null}), &schema).expect_err("excluded string");
        let text = err.to_string();
        assert!(matches!(err, RepairError::Ambiguous(_)), "{text}");
        assert!(text.contains("'a'"), "{text}");
        assert!(text.contains("excluded by not"), "{text}");
    }

    #[test]
    fn one_of_does_not_drop_a_key_when_the_branch_still_misses() {
        let schema = json!({
            "oneOf": [{
                "additionalProperties": false,
                "allOf": [{"properties": {"a": {"type": "integer"}}}],
                "properties": {"n": {"type": "string"}},
                "type": "object"
            }, {
                "additionalProperties": false,
                "properties": {"b": {"allOf": [{"type": "integer"}, {"type": "integer"}]}},
                "type": "object"
            }]
        });
        let value = json!({"b": null, "n": null});
        let repaired = normalize(&value, &schema).expect("both branches miss");
        assert_eq!(repaired.value, value);
        assert!(repaired.rewrites.is_empty(), "{repaired:?}");
    }

    #[test]
    fn number_string_rewrite_points_at_the_property() {
        let schema = json!({
            "type": "object",
            "properties": {"a": {"type": "integer", "maximum": 3}}
        });
        let repaired = normalize(&json!({"a": "1"}), &schema).expect("inside");
        assert_eq!(repaired.value["a"], 1);
        let note = repaired
            .rewrites
            .iter()
            .find(|item| item.kind == RewriteKind::NumberString)
            .expect("number string");
        assert_eq!(note.detail, "integer string 1");
        assert_eq!(note.pointer.as_deref(), Some("/a"));

        let err = normalize(&json!({"a": "9"}), &schema).expect_err("bound");
        assert_eq!(
            err.to_string(),
            "/a: coerced value is outside the schema bounds"
        );
    }

    #[test]
    fn syntax_repair_keeps_its_sentence_without_a_pointer() {
        match repair_json("{a: 1}") {
            RepairOutcome::Repaired { repairs, .. } => {
                assert!(repairs.iter().any(|item| {
                    item.pointer.is_none() && item.detail.contains("quoted bare keys")
                }));
            }
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn option_turns_off_path_backslashes_only() {
        let raw = r#"{path: "C:\temp\file"}"#;
        let on = repair_args(&RepairRequest::new("read", raw, None)).expect("on");
        assert_eq!(on.value["path"], "C:\\temp\\file");
        let mut options = RepairOptions::new();
        options.path_backslashes = false;
        let off =
            repair_args(&RepairRequest::new("read", raw, None).with_options(options)).expect("off");
        assert!(
            off.rewrites
                .iter()
                .any(|item| item.kind == RewriteKind::Syntax)
        );
        assert!(off.rewrites.iter().all(|item| {
            !item.detail.contains("windows path") && !item.detail.contains("invalid escape")
        }));
        let text = off.value["path"].as_str().expect("string");
        assert!(text.contains('\t'));
        assert!(text.contains('\u{c}'));
        assert!(!text.contains('\\'));
    }

    #[test]
    fn option_turns_off_alias_renames() {
        let schema = json!({"type": "object", "properties": {"path": {"type": "string"}}});
        let raw = r#"{"file": "a.rs"}"#;
        let on = repair_args(&RepairRequest::new("read", raw, Some(&schema))).expect("on");
        assert_eq!(on.value["path"], "a.rs");
        let mut options = RepairOptions::new();
        options.aliases = false;
        let off =
            repair_args(&RepairRequest::new("read", raw, Some(&schema)).with_options(options))
                .expect("off");
        assert_eq!(off.value["file"], "a.rs");
        assert!(off.value.get("path").is_none());

        let aliased = json!({
            "type": "object",
            "properties": {"content": {"type": "string", "x-aliases": ["text"]}}
        });
        let raw = r#"{"text": "hi"}"#;
        let on = repair_args(&RepairRequest::new("read", raw, Some(&aliased))).expect("alias on");
        assert_eq!(on.value["content"], "hi");
        let off =
            repair_args(&RepairRequest::new("read", raw, Some(&aliased)).with_options(options))
                .expect("alias off");
        assert_eq!(off.value["text"], "hi");
        assert!(off.value.get("content").is_none());
    }

    #[test]
    fn option_turns_off_truncation_closing() {
        let raw = r#"{"file": "a.rs""#;
        let on = repair_args(&RepairRequest::new("read", raw, None)).expect("on");
        assert!(
            on.rewrites
                .iter()
                .any(|item| item.kind == RewriteKind::ClosedTruncation)
        );
        let mut options = RepairOptions::new();
        options.truncation = false;
        let err = repair_args(&RepairRequest::new("read", raw, None).with_options(options))
            .expect_err("truncated");
        assert!(matches!(err, RepairError::Unfixable(_)));
        let bare = r#"{file: "a.rs"}"#;
        let off = repair_args(&RepairRequest::new("read", bare, None).with_options(options))
            .expect("bare key");
        assert_eq!(off.value["file"], "a.rs");
        assert!(
            off.rewrites
                .iter()
                .all(|item| item.kind != RewriteKind::ClosedTruncation)
        );
    }

    #[test]
    fn xml_parameter_body_uses_the_caller_repair_options() {
        let truncated = r#"<parameter name="meta">{"ok": true</parameter>"#;
        match repair_json(truncated) {
            RepairOutcome::Repaired { value, repairs } => {
                assert_eq!(value["meta"]["ok"], true);
                assert!(
                    repairs
                        .iter()
                        .any(|item| item.kind == RewriteKind::ClosedTruncation)
                );
            }
            other => panic!("default truncation {other:?}"),
        }
        let mut options = RepairOptions::new();
        options.truncation = false;
        match repair_json_with(truncated, options) {
            RepairOutcome::Repaired { value, repairs } => {
                assert_eq!(value["meta"], "{\"ok\": true");
                assert!(
                    repairs
                        .iter()
                        .all(|item| item.kind != RewriteKind::ClosedTruncation)
                );
            }
            other => panic!("truncation off {other:?}"),
        }

        let path = r#"<parameter name="meta">{"path": "C:\temp\file"}</parameter>"#;
        match repair_json(path) {
            RepairOutcome::Repaired { value, .. } | RepairOutcome::Valid(value) => {
                assert_eq!(value["meta"]["path"], "C:\\temp\\file");
            }
            other => panic!("default path {other:?}"),
        }
        let mut options = RepairOptions::new();
        options.path_backslashes = false;
        match repair_json_with(path, options) {
            RepairOutcome::Repaired { value, .. } | RepairOutcome::Valid(value) => {
                let text = value["meta"]["path"].as_str().expect("path");
                assert!(text.contains('\t'), "{text:?}");
                assert!(text.contains('\u{c}'), "{text:?}");
                assert!(!text.contains('\\'), "{text:?}");
            }
            other => panic!("path backslashes off {other:?}"),
        }
    }

    #[test]
    fn embedded_json_parses_one_object_or_array_string() {
        let schema = json!({
            "type": "object",
            "properties": {"a": {"type": "object"}}
        });
        let raw = r#"{"a":"{\"b\":1}"}"#;
        let off = repair_args(&RepairRequest::new("t", raw, Some(&schema))).expect("off");
        assert_eq!(off.value["a"], "{\"b\":1}");
        assert!(
            off.rewrites
                .iter()
                .all(|item| item.kind != RewriteKind::JsonString)
        );

        let mut options = RepairOptions::new();
        options.embedded_json = true;
        let on = repair_args(&RepairRequest::new("t", raw, Some(&schema)).with_options(options))
            .expect("on");
        assert_eq!(on.value["a"], json!({"b": 1}));
        assert!(on.rewrites.iter().any(|item| {
            item.kind == RewriteKind::JsonString && item.detail == "parsed json object"
        }));

        let root = repair_args(
            &RepairRequest::new("t", r#""{\"a\":1}""#, Some(&json!({"type": "object"})))
                .with_options(options),
        )
        .expect("root");
        assert_eq!(root.value, json!({"a": 1}));

        let array_schema = json!({"type": "array"});
        let array = repair_args(
            &RepairRequest::new("t", r#""[1,2]""#, Some(&array_schema)).with_options(options),
        )
        .expect("array");
        assert_eq!(array.value, json!([1, 2]));
        assert!(array.rewrites.iter().any(|item| {
            item.kind == RewriteKind::JsonString && item.detail == "parsed json array"
        }));

        let broken = repair_args(
            &RepairRequest::new("t", r#""not json""#, Some(&array_schema)).with_options(options),
        )
        .expect("not json");
        assert_eq!(broken.value, "not json");
        assert!(
            broken
                .rewrites
                .iter()
                .all(|item| item.kind != RewriteKind::JsonString)
        );

        let union = json!({"type": ["string", "object"]});
        let kept = repair_args(
            &RepairRequest::new("t", r#""{\"b\":1}""#, Some(&union)).with_options(options),
        )
        .expect("string allowed");
        assert_eq!(kept.value, "{\"b\":1}");

        let number = repair_args(
            &RepairRequest::new("t", r#""1""#, Some(&json!({"type": "object"})))
                .with_options(options),
        )
        .expect("number string");
        assert_eq!(number.value, "1");

        let doubled = schema::normalize_with(
            &Value::String(r#""{\"b\":1}""#.into()),
            &json!({"type": "object"}),
            options,
        )
        .expect("one level");
        assert_eq!(doubled.value, r#""{\"b\":1}""#);
        assert!(
            doubled
                .rewrites
                .iter()
                .all(|item| item.kind != RewriteKind::JsonString)
        );
    }

    #[test]
    fn wrap_scalar_makes_one_array_item() {
        let strings = json!({"type": "array", "items": {"type": "string"}});
        let off = repair_args(&RepairRequest::new("t", r#""a""#, Some(&strings))).expect("off");
        assert_eq!(off.value, "a");

        let mut options = RepairOptions::new();
        options.wrap_scalar = true;
        let on =
            repair_args(&RepairRequest::new("t", r#""a""#, Some(&strings)).with_options(options))
                .expect("on");
        assert_eq!(on.value, json!(["a"]));
        assert!(on.rewrites.iter().any(|item| {
            item.kind == RewriteKind::WrappedScalar && item.detail == "wrapped scalar in an array"
        }));

        let integers = json!({"type": "array", "items": {"type": "integer"}});
        let coerced =
            repair_args(&RepairRequest::new("t", r#""1""#, Some(&integers)).with_options(options))
                .expect("integer item");
        assert_eq!(coerced.value, json!([1]));

        let err = repair_args(
            &RepairRequest::new("t", r#""hello""#, Some(&integers)).with_options(options),
        )
        .expect_err("bad item");
        assert!(matches!(err, RepairError::Ambiguous(_)), "{err}");
        assert!(err.to_string().contains("item schema"), "{err}");

        let kept =
            repair_args(&RepairRequest::new("t", r#"["a"]"#, Some(&strings)).with_options(options))
                .expect("already an array");
        assert_eq!(kept.value, json!(["a"]));
        assert!(
            kept.rewrites
                .iter()
                .all(|item| item.kind != RewriteKind::WrappedScalar)
        );

        let union = json!({"type": ["array", "object"]});
        let objectish =
            repair_args(&RepairRequest::new("t", r#""a""#, Some(&union)).with_options(options))
                .expect("object union");
        assert_eq!(objectish.value, "a");
    }

    #[test]
    fn path_alias_does_not_rename_a_branch_property() {
        fn expect_conflict(schema: &Value, value: Value, key: &str, target: &str) {
            let err = normalize(&value, schema).expect_err("alias conflict");
            assert_eq!(
                err.to_string(),
                format!(
                    "'{key}' is named by a schema branch and is also a path alias for '{target}'"
                )
            );
        }

        let closed = json!({
            "type": "object",
            "properties": {
                "mode": {"type": "string"},
                "path": {"type": "string"}
            },
            "additionalProperties": false,
            "allOf": [{"properties": {"file": {"type": "string"}}}]
        });
        expect_conflict(&closed, json!({"mode": "r", "file": "a"}), "file", "path");

        let unevaluated = json!({
            "type": "object",
            "properties": {
                "mode": {"type": "string"},
                "path": {"type": "string"}
            },
            "unevaluatedProperties": false,
            "allOf": [{"properties": {"file": {"type": "string"}}}]
        });
        expect_conflict(
            &unevaluated,
            json!({"mode": "r", "file": "a"}),
            "file",
            "path",
        );

        let open = json!({
            "type": "object",
            "properties": {
                "mode": {"type": "string"},
                "path": {"type": "string"}
            },
            "allOf": [{"properties": {"file": {"type": "string"}}}]
        });
        expect_conflict(&open, json!({"file": "a"}), "file", "path");

        let reverse = json!({
            "type": "object",
            "properties": {"file": {"type": "string"}},
            "additionalProperties": false,
            "allOf": [{"properties": {"path": {"type": "string"}}}]
        });
        expect_conflict(&reverse, json!({"path": "a.rs"}), "path", "file");

        let file_path = json!({
            "type": "object",
            "properties": {"path": {"type": "string"}},
            "additionalProperties": false,
            "allOf": [{"properties": {"file_path": {"type": "string"}}}]
        });
        expect_conflict(
            &file_path,
            json!({"file_path": "a.rs"}),
            "file_path",
            "path",
        );

        let plain = json!({
            "type": "object",
            "properties": {"path": {"type": "string"}},
            "additionalProperties": false
        });
        let repaired = normalize(&json!({"file": "a.rs"}), &plain).expect("plain rename");
        assert_eq!(repaired.value, json!({"path": "a.rs"}));

        let line = json!({
            "type": "object",
            "properties": {"mode": {"type": "string"}},
            "additionalProperties": false,
            "allOf": [{"properties": {"line": {"type": "integer"}}}]
        });
        let err = normalize(&json!({"mode": "r", "line": "3"}), &line).expect_err("line");
        assert!(
            err.to_string().contains("named by a schema branch")
                && err.to_string().contains("additionalProperties"),
            "{err}"
        );

        let both = json!({
            "type": "object",
            "properties": {
                "path": {"type": "string", "x-aliases": ["file"]}
            },
            "allOf": [{"properties": {"file": {"type": "string"}}}]
        });
        expect_conflict(&both, json!({"file": "a.rs"}), "file", "path");
    }

    #[test]
    fn pattern_properties_block_an_alias_rename() {
        let closed = json!({
            "type": "object",
            "properties": {"path": {"type": "string"}},
            "additionalProperties": false,
            "patternProperties": {"^file$": {"type": "integer"}}
        });
        let err = normalize(&json!({"file": "a.rs"}), &closed).expect_err("pattern owns file");
        assert_eq!(
            err.to_string(),
            "unknown key 'file' may be allowed by patternProperties"
        );

        let unevaluated = json!({
            "type": "object",
            "properties": {"path": {"type": "string"}},
            "unevaluatedProperties": false,
            "allOf": [{"patternProperties": {"^file$": {"type": "integer"}}}]
        });
        let err = normalize(&json!({"file": "a.rs"}), &unevaluated).expect_err("evaluated pattern");
        assert_eq!(
            err.to_string(),
            "unknown key 'file' may be evaluated by patternProperties"
        );

        let aliased = json!({
            "type": "object",
            "properties": {
                "content": {"type": "string", "x-aliases": ["text"]}
            },
            "additionalProperties": false,
            "patternProperties": {"^text$": {"type": "string"}}
        });
        let err = normalize(&json!({"text": "hi"}), &aliased).expect_err("alias pattern");
        assert_eq!(
            err.to_string(),
            "unknown key 'text' may be allowed by patternProperties"
        );

        let plain = json!({
            "type": "object",
            "properties": {"path": {"type": "string"}},
            "additionalProperties": false
        });
        let repaired = normalize(&json!({"file": "a.rs"}), &plain).expect("plain rename");
        assert_eq!(repaired.value, json!({"path": "a.rs"}));

        let alias = json!({
            "type": "object",
            "properties": {
                "content": {"type": "string", "x-aliases": ["text"]}
            },
            "additionalProperties": false
        });
        let repaired = normalize(&json!({"text": "hi"}), &alias).expect("alias rename");
        assert_eq!(repaired.value, json!({"content": "hi"}));

        let open = json!({
            "type": "object",
            "properties": {"path": {"type": "string"}},
            "patternProperties": {"^file$": {"type": "integer"}}
        });
        let repaired = normalize(&json!({"file": "a.rs"}), &open).expect("open pattern");
        assert_eq!(repaired.value, json!({"path": "a.rs"}));
    }

    #[test]
    fn two_path_properties_are_ambiguous() {
        let schema = json!({
            "type": "object",
            "properties": {
                "file": {"type": "string"},
                "path": {"type": "string"}
            }
        });
        let err = normalize(&json!({"filepath": "a.rs"}), &schema).unwrap_err();
        assert!(matches!(err, RepairError::Ambiguous(_)));
    }

    #[test]
    fn applicators_keep_the_outer_property_schema() {
        let bounded = json!({
            "properties": {"n": {"type": "integer", "maximum": 10}},
            "allOf": [{"properties": {"n": {"type": "integer"}}}]
        });
        let err = normalize(&json!({"n": "50"}), &bounded).expect_err("too big");
        assert!(matches!(err, RepairError::Ambiguous(_)), "{err}");
        let repaired = normalize(&json!({"n": "5"}), &bounded).expect("inside");
        assert_eq!(repaired.value["n"], 5);

        let closed = json!({
            "properties": {"n": {"type": "integer"}},
            "additionalProperties": false,
            "allOf": [{"properties": {"n": {"type": "integer"}}}]
        });
        let err = normalize(&json!({"n": "5", "extra": 1, "more": 2}), &closed).expect_err("two");
        assert!(matches!(err, RepairError::Ambiguous(_)), "{err}");

        let text = json!({
            "properties": {"flag": {"type": "string"}},
            "if": {"properties": {"flag": {"type": "boolean"}}},
            "then": {"properties": {"flag": {"type": "boolean"}}}
        });
        let err = normalize(&json!({"flag": "true"}), &text).expect_err("outer string");
        assert!(matches!(err, RepairError::Ambiguous(_)), "{err}");

        let one = json!({
            "properties": {"n": {"type": "integer", "maximum": 10}},
            "oneOf": [{"properties": {"n": {"type": "integer"}}}]
        });
        let err = normalize(&json!({"n": "50"}), &one).expect_err("oneOf");
        assert!(matches!(err, RepairError::Ambiguous(_)), "{err}");
    }

    #[test]
    fn huge_integers_do_not_skip_bounds_or_enums() {
        let bounded = json!({"type": "integer", "maximum": 100});
        let err = normalize(&json!("9007199254740993"), &bounded).expect_err("huge");
        assert!(matches!(err, RepairError::Ambiguous(_)), "{err}");
        let choices = json!({"enum": [9007199254740992_i64]});
        let kept = normalize(&json!("9007199254740993"), &choices).expect("not a member");
        assert_eq!(kept.value, json!("9007199254740993"));
        assert!(kept.rewrites.is_empty(), "{:?}", kept.rewrites);
        let exact = json!({"const": 1});
        let repaired = normalize(&json!(1.0), &exact).expect("one");
        assert_eq!(repaired.value, 1);

        let fractional = json!({"type": "integer", "maximum": 10.5});
        let err = normalize(&json!("11"), &fractional).expect_err("fraction");
        assert!(matches!(err, RepairError::Ambiguous(_)), "{err}");
        let repaired = normalize(&json!("10"), &fractional).expect("under");
        assert_eq!(repaired.value, 10);
        let far = json!({"type": "integer", "maximum": 10.5});
        let err = normalize(&json!("9007199254740993"), &far).expect_err("far above");
        assert!(matches!(err, RepairError::Ambiguous(_)), "{err}");
        let low = json!({"type": "integer", "minimum": 10.5});
        let err = normalize(&json!("-9007199254740993"), &low).expect_err("far below");
        assert!(matches!(err, RepairError::Ambiguous(_)), "{err}");
    }

    #[test]
    fn property_x_aliases_rename_before_a_closed_object_drops_them() {
        let schema = json!({
            "type": "object",
            "properties": {
                "content": {
                    "type": "string",
                    "x-aliases": ["text", "body", "contents"]
                },
                "path": {"type": "string", "x-aliases": ["target"]}
            },
            "required": ["path", "content"],
            "additionalProperties": false
        });
        let repaired = normalize(&json!({"path": "a.rs", "text": "hi"}), &schema).expect("text");
        assert_eq!(repaired.value, json!({"path": "a.rs", "content": "hi"}));
        assert!(
            repaired
                .rewrites
                .iter()
                .any(|item| item.detail == "renamed text to content")
        );

        let repaired = normalize(&json!({"target": "a.rs", "body": "hi"}), &schema).expect("both");
        assert_eq!(repaired.value["path"], "a.rs");
        assert_eq!(repaired.value["content"], "hi");

        let unevaluated = json!({
            "properties": {
                "content": {"type": "string", "x-aliases": ["text"]},
                "path": {"type": "string"}
            },
            "required": ["path", "content"],
            "unevaluatedProperties": false
        });
        let repaired =
            normalize(&json!({"path": "a.rs", "text": "hi"}), &unevaluated).expect("unevaluated");
        assert_eq!(repaired.value["content"], "hi");

        let closed_path = json!({
            "properties": {"path": {"type": "string"}},
            "required": ["path"],
            "additionalProperties": false
        });
        let err = normalize(&json!({"path": "a.rs", "text": "hi"}), &closed_path).expect("drop");
        assert_eq!(err.value, json!({"path": "a.rs"}));
        assert!(
            err.rewrites
                .iter()
                .any(|item| item.detail.contains("dropped"))
        );

        let err = normalize(&json!({"target": "a.rs"}), &closed_path).expect_err("not global");
        assert!(matches!(err, RepairError::Ambiguous(_)), "{err}");

        let command = json!({
            "properties": {
                "command": {"type": "string", "x-aliases": ["cmd", "shell"]}
            },
            "required": ["command"],
            "additionalProperties": false
        });
        let repaired = normalize(&json!({"cmd": "echo hi"}), &command).expect("cmd");
        assert_eq!(repaired.value["command"], "echo hi");

        let both = json!({
            "properties": {
                "content": {"type": "string", "x-aliases": ["text"]},
                "note": {"type": "string", "x-aliases": ["text"]}
            }
        });
        let err = normalize(&json!({"text": "hi"}), &both).expect_err("two");
        assert!(matches!(err, RepairError::Ambiguous(_)), "{err}");

        let disagree = json!({
            "properties": {
                "content": {"type": "string", "x-aliases": ["text"]}
            }
        });
        let repaired = normalize(&json!({"content": "a", "text": "b"}), &disagree).expect("drop");
        assert_eq!(repaired.value["content"], "a");
        assert!(
            repaired
                .rewrites
                .iter()
                .any(|item| item.detail == "dropped alias text"),
            "{:?}",
            repaired.rewrites
        );
        let repaired = normalize(&json!({"content": "a", "text": "a"}), &disagree).expect("same");
        assert_eq!(repaired.value, json!({"content": "a"}));
        assert!(
            repaired
                .rewrites
                .iter()
                .any(|item| item.detail == "dropped duplicate alias text")
        );
    }

    #[test]
    fn duplicate_alias_matches_after_coercion() {
        let schema = json!({
            "type": "object",
            "properties": {
                "content": {"type": "integer", "x-aliases": ["text"]}
            },
            "additionalProperties": false
        });
        let repaired = normalize(&json!({"content": "hi", "text": "hi"}), &schema).expect("text");
        assert_eq!(repaired.value, json!({"content": "hi"}));
        assert!(
            repaired
                .rewrites
                .iter()
                .any(|item| item.detail == "dropped duplicate alias text")
        );

        for raw in [
            json!({"content": "1", "text": "1"}),
            json!({"text": "1", "content": "1"}),
            json!({"content": "1", "text": " 1 "}),
            json!({"content": 1, "text": 1}),
        ] {
            let repaired = normalize(&raw, &schema).expect("same number");
            assert_eq!(repaired.value, json!({"content": 1}), "{raw}");
            assert!(
                repaired
                    .rewrites
                    .iter()
                    .any(|item| item.detail == "dropped duplicate alias text"),
                "{raw} {:?}",
                repaired.rewrites
            );
        }
        let repaired = normalize(&json!({"content": "1", "text": "2"}), &schema).expect("differ");
        assert_eq!(repaired.value["content"], 1);
        assert!(
            repaired
                .rewrites
                .iter()
                .any(|item| item.detail == "dropped alias text"),
            "{:?}",
            repaired.rewrites
        );

        let repaired = normalize(&json!({"text": "1"}), &schema).expect("alias");
        assert_eq!(repaired.value, json!({"content": 1}));
        assert!(
            repaired
                .rewrites
                .iter()
                .any(|item| item.detail == "renamed text to content")
        );
        let repaired = normalize(&json!({"content": "1"}), &schema).expect("canonical");
        assert_eq!(repaired.value, json!({"content": 1}));

        let late = json!({
            "type": "object",
            "properties": {
                "z": {"type": "integer", "x-aliases": ["a"]}
            },
            "additionalProperties": false
        });
        let repaired = normalize(&json!({"z": "1", "a": "1"}), &late).expect("alias first");
        assert_eq!(repaired.value, json!({"z": 1}));
        let early = json!({
            "type": "object",
            "properties": {
                "a": {"type": "integer", "x-aliases": ["z"]}
            },
            "additionalProperties": false
        });
        let repaired = normalize(&json!({"a": "1", "z": "1"}), &early).expect("canonical first");
        assert_eq!(repaired.value, json!({"a": 1}));
    }

    #[test]
    fn any_of_with_no_match_is_not_ok() {
        let schema = json!({
            "anyOf": [
                {"type": "integer", "maximum": 10},
                {"type": "boolean"}
            ]
        });
        let err = normalize(&json!("50"), &schema).expect_err("no branch");
        assert!(matches!(err, RepairError::Ambiguous(_)), "{err}");
        let repaired = normalize(&json!("5"), &schema).expect("integer");
        assert_eq!(repaired.value, 5);
        let repaired = normalize(&json!("true"), &schema).expect("bool");
        assert_eq!(repaired.value, true);
        let kept = normalize(&json!("hello"), &schema).expect("neither");
        assert_eq!(kept.value, "hello");
        assert!(kept.rewrites.is_empty());
    }

    #[test]
    fn alias_bound_error_names_the_canonical_key() {
        let schema = json!({
            "type": "object",
            "properties": {
                "content": {"type": "integer", "maximum": 10, "x-aliases": ["text"]}
            },
            "additionalProperties": false
        });
        let err = normalize(&json!({"content": "50", "text": "1"}), &schema).expect_err("both");
        assert!(err.to_string().contains("/content"), "{err}");
        let late = json!({
            "type": "object",
            "properties": {
                "z": {"type": "integer", "maximum": 10, "x-aliases": ["a"]}
            },
            "additionalProperties": false
        });
        let err = normalize(&json!({"z": "50", "a": "1"}), &late).expect_err("alias first");
        assert_eq!(
            err.to_string(),
            "/z: coerced value is outside the schema bounds"
        );
        let err = normalize(&json!({"text": "50"}), &schema).expect_err("alias");
        assert!(err.to_string().contains("/text"), "{err}");
    }

    #[test]
    fn whitespace_around_a_typed_string_is_trimmed() {
        let schema = json!({
            "type": "object",
            "properties": {
                "ok": {"type": "boolean"},
                "n": {"type": "integer"}
            }
        });
        let repaired = normalize(&json!({"ok": " true ", "n": " 3\n"}), &schema).expect("trim");
        assert_eq!(repaired.value["ok"], true);
        assert_eq!(repaired.value["n"], 3);
        let repaired = normalize(&json!({"ok": "true story", "n": " 01 "}), &schema).expect("keep");
        assert_eq!(repaired.value["ok"], "true story");
        assert_eq!(repaired.value["n"], " 01 ");
    }

    #[test]
    fn boolean_and_integer_strings() {
        let schema = json!({
            "type": "object",
            "properties": {
                "force": {"type": "boolean"},
                "line": {"type": "integer"}
            }
        });
        let repaired = normalize(&json!({"force": "true", "line": "3"}), &schema).expect("coerce");
        assert_eq!(repaired.value["force"], true);
        assert_eq!(repaired.value["line"], 3);
    }

    #[test]
    fn type_union_coerces_when_string_is_absent() {
        let schema = json!({
            "type": "object",
            "properties": {
                "force": {"type": ["boolean", "null"]},
                "line": {"type": ["integer", "null"]},
                "ratio": {"type": ["number", "null"]}
            }
        });
        let repaired = normalize(
            &json!({"force": "false", "line": "4", "ratio": "1.5"}),
            &schema,
        )
        .expect("union");
        assert_eq!(repaired.value["force"], false);
        assert_eq!(repaired.value["line"], 4);
        assert_eq!(repaired.value["ratio"], 1.5);
    }

    #[test]
    fn type_union_with_string_keeps_the_text() {
        let schema = json!({
            "type": "object",
            "properties": {
                "force": {"type": ["string", "boolean"]}
            }
        });
        let repaired = normalize(&json!({"force": "true"}), &schema).expect("keep");
        assert_eq!(repaired.value["force"], "true");
        assert!(repaired.rewrites.is_empty());
    }

    #[test]
    fn two_unknown_keys_are_refused() {
        let schema = json!({
            "type": "object",
            "additionalProperties": false,
            "properties": {"file": {"type": "string"}},
            "required": ["file"]
        });
        let err = normalize(&json!({"file": "a.rs", "a": 1, "b": 2}), &schema).unwrap_err();
        assert!(matches!(err, RepairError::Ambiguous(_)));
    }

    #[test]
    fn unknown_key_stays_unfixed_when_required_is_missing() {
        let schema = json!({
            "type": "object",
            "additionalProperties": false,
            "properties": {"file": {"type": "string"}},
            "required": ["file"]
        });
        let err = normalize(&json!({"note": "x"}), &schema).unwrap_err();
        assert!(matches!(err, RepairError::Ambiguous(_)), "{err:?}");
    }

    #[test]
    fn only_unknown_key_is_not_dropped() {
        let schema = json!({
            "type": "object",
            "additionalProperties": false,
            "properties": {"file": {"type": "string"}}
        });
        let err = normalize(&json!({"note": "x"}), &schema).unwrap_err();
        assert!(matches!(err, RepairError::Ambiguous(_)), "{err:?}");
    }

    #[test]
    fn additional_property_schema_coerces_unknown_values() {
        let schema = json!({
            "additionalProperties": {"type": "integer"}
        });
        let repaired = normalize(&json!({"n": "1", "m": "2"}), &schema).expect("coerce");
        assert_eq!(repaired.value["n"], 1);
        assert_eq!(repaired.value["m"], 2);
        assert!(
            repaired
                .rewrites
                .iter()
                .any(|rewrite| rewrite.detail.contains("integer"))
        );

        let mixed = json!({
            "properties": {"flag": {"type": "boolean"}},
            "additionalProperties": {"type": "integer"}
        });
        let repaired = normalize(&json!({"flag": "true", "n": "3"}), &mixed).expect("coerce");
        assert_eq!(repaired.value["flag"], true);
        assert_eq!(repaired.value["n"], 3);

        let nested = json!({
            "additionalProperties": {
                "type": "object",
                "properties": {"n": {"type": "integer"}}
            }
        });
        let repaired = normalize(&json!({"child": {"n": "4"}}), &nested).expect("coerce");
        assert_eq!(repaired.value["child"]["n"], 4);

        let kept = normalize(&json!({"n": "hello"}), &schema).expect("keep");
        assert_eq!(kept.value["n"], "hello");
        assert!(kept.rewrites.is_empty());

        let parameters = json!({
            "parameters": {"additionalProperties": {"type": "integer"}}
        });
        let repaired = normalize(&json!({"n": "8"}), &parameters).expect("parameters");
        assert_eq!(repaired.value["n"], 8);

        let open = json!({"additionalProperties": true});
        let repaired = normalize(&json!({"n": "1"}), &open).expect("open");
        assert_eq!(repaired.value["n"], "1");
        assert!(repaired.rewrites.is_empty());

        let patterned = json!({
            "additionalProperties": {"type": "integer"},
            "patternProperties": {"^x-": {"type": "string"}}
        });
        let kept = normalize(&json!({"x-note": "1"}), &patterned).expect("pattern schema");
        assert_eq!(kept.value["x-note"], "1");
        let coerced = normalize(&json!({"other": "2"}), &patterned).expect("additional");
        assert_eq!(coerced.value["other"], 2);
    }

    #[test]
    fn pattern_properties_are_not_dropped() {
        let schema = json!({
            "type": "object",
            "additionalProperties": false,
            "properties": {"file": {"type": "string"}},
            "required": ["file"],
            "patternProperties": {"^x-": {"type": "string"}}
        });
        let repaired = normalize(&json!({"file": "a.rs", "x-note": "hi"}), &schema).expect("keep");
        assert_eq!(repaired.value, json!({"file": "a.rs", "x-note": "hi"}));
    }

    #[test]
    fn pattern_properties_match_the_key() {
        let schema = json!({
            "type": "object",
            "properties": {"a": {"type": "integer"}},
            "patternProperties": {"^x": {"type": "integer"}},
            "additionalProperties": false
        });
        let repaired = normalize(&json!({"a": "1", "extra": "2"}), &schema).expect("drop extra");
        assert_eq!(repaired.value, json!({"a": 1}));
        let repaired = normalize(&json!({"a": "1", "x": "2"}), &schema).expect("match");
        assert_eq!(repaired.value, json!({"a": 1, "x": 2}));

        let owned = json!({
            "type": "object",
            "properties": {"path": {"type": "string"}},
            "additionalProperties": false,
            "patternProperties": {"^file$": {"type": "integer"}}
        });
        let err = normalize(&json!({"file": "a.rs"}), &owned).expect_err("alias pattern");
        assert_eq!(
            err.to_string(),
            "unknown key 'file' may be allowed by patternProperties"
        );

        let bad = json!({
            "type": "object",
            "properties": {"a": {"type": "string"}},
            "additionalProperties": false,
            "patternProperties": {"(?=a)": {"type": "integer"}}
        });
        let err = normalize(&json!({"a": "1", "extra": 2}), &bad).expect_err("bad pattern");
        assert_eq!(
            err.to_string(),
            "patternProperties pattern was not evaluated"
        );
        // `a` is a known property, so the bad pattern is not compiled.
        let kept = normalize(&json!({"a": "1"}), &bad).expect("known key");
        assert_eq!(kept.value, json!({"a": "1"}));

        let missed = json!({
            "type": "object",
            "properties": {"path": {"type": "string"}},
            "additionalProperties": false,
            "patternProperties": {"^x": {"type": "integer"}}
        });
        let repaired = normalize(&json!({"file": "a.rs"}), &missed).expect("rename");
        assert_eq!(repaired.value, json!({"path": "a.rs"}));
    }

    #[test]
    fn one_unknown_key_is_dropped_when_required_is_present() {
        let schema = json!({
            "type": "object",
            "additionalProperties": false,
            "properties": {"file": {"type": "string"}},
            "required": ["file"]
        });
        let repaired = normalize(&json!({"file": "a.rs", "note": "x"}), &schema).expect("drop");
        assert!(repaired.value.get("note").is_none());
        assert_eq!(repaired.value["file"], "a.rs");
    }

    #[test]
    fn valid_json_without_schema_is_not_rewritten() {
        let repaired = repair_args(&RepairRequest {
            tool_name: "edit_file",
            raw: r#"{"path": "a.rs"}"#,
            schema: None,
            options: RepairOptions::default(),
        })
        .expect("valid");
        assert!(repaired.rewrites.is_empty());
        assert_eq!(repaired.value["path"], "a.rs");
    }

    #[test]
    fn blank_input_follows_the_schema_type() {
        let array = json!({"type": "array", "items": {"type": "string"}});
        let repaired = repair_args(&RepairRequest {
            tool_name: "list",
            raw: " \n",
            schema: Some(&array),
            options: RepairOptions::default(),
        })
        .expect("array");
        assert_eq!(repaired.value, json!([]));
        assert!(
            repaired
                .rewrites
                .iter()
                .any(|item| item.kind == RewriteKind::Empty && item.detail == "empty input is []")
        );

        let text = json!({"type": "string"});
        let err = repair_args(&RepairRequest {
            tool_name: "echo",
            raw: "",
            schema: Some(&text),
            options: RepairOptions::default(),
        })
        .unwrap_err();
        assert!(
            matches!(err, RepairError::Unfixable(ref reason) if reason.contains("echo")),
            "{err:?}"
        );

        let number = json!({"type": "integer"});
        let err = repair_args(&RepairRequest {
            tool_name: "count",
            raw: "\u{feff}",
            schema: Some(&number),
            options: RepairOptions::default(),
        })
        .unwrap_err();
        assert!(matches!(err, RepairError::Unfixable(_)), "{err:?}");

        let either = json!({"type": ["object", "array"]});
        let err = repair_args(&RepairRequest {
            tool_name: "box",
            raw: "",
            schema: Some(&either),
            options: RepairOptions::default(),
        })
        .unwrap_err();
        assert!(
            matches!(err, RepairError::Ambiguous(ref reason) if reason.contains("box")),
            "{err:?}"
        );

        let array_or_null = json!({"type": ["array", "null"]});
        let repaired = repair_args(&RepairRequest {
            tool_name: "list",
            raw: "",
            schema: Some(&array_or_null),
            options: RepairOptions::default(),
        })
        .expect("array or null");
        assert_eq!(repaired.value, json!([]));
    }

    #[test]
    fn blank_input_is_empty_object() {
        for raw in ["", "   ", "\n\t", "\u{feff}"] {
            let repaired = repair_args(&RepairRequest {
                tool_name: "edit_file",
                raw,
                schema: None,
                options: RepairOptions::default(),
            })
            .unwrap_or_else(|err| panic!("{raw:?}: {err}"));
            assert_eq!(repaired.value, json!({}), "{raw:?}");
            assert!(
                repaired
                    .rewrites
                    .iter()
                    .any(|item| item.kind == RewriteKind::Empty),
                "{raw:?} {repaired:?}"
            );
        }
    }

    #[test]
    fn blank_input_ignores_parameters_on_a_schema() {
        let with_properties = json!({
            "properties": {"n": {"type": "integer"}},
            "parameters": {"type": "array"}
        });
        let repaired = repair_args(&RepairRequest {
            tool_name: "count",
            raw: "  ",
            schema: Some(&with_properties),
            options: RepairOptions::default(),
        })
        .expect("properties stay an object");
        assert_eq!(repaired.value, json!({}));

        let wrapper = json!({
            "name": "t",
            "description": "read",
            "parameters": {"type": "object"}
        });
        let repaired = repair_args(&RepairRequest {
            tool_name: "t",
            raw: "  ",
            schema: Some(&wrapper),
            options: RepairOptions::default(),
        })
        .expect("tool wrapper");
        assert_eq!(repaired.value, json!({}));

        let typed_array = json!({
            "type": "array",
            "parameters": {"type": "object"}
        });
        let repaired = repair_args(&RepairRequest {
            tool_name: "list",
            raw: "  ",
            schema: Some(&typed_array),
            options: RepairOptions::default(),
        })
        .expect("typed array");
        assert_eq!(repaired.value, json!([]));

        let documented = json!({
            "$schema": "https://json-schema.org/draft/2020-12/schema",
            "$defs": {"item": {"type": "string"}},
            "parameters": {"type": "array"}
        });
        let repaired = repair_args(&RepairRequest {
            tool_name: "count",
            raw: "  ",
            schema: Some(&documented),
            options: RepairOptions::default(),
        })
        .expect("schema document stays an object");
        assert_eq!(repaired.value, json!({}));
    }

    #[test]
    fn garbage_stays_unfixable() {
        assert!(matches!(
            repair_json("this is not json at all }{[]"),
            RepairOutcome::Unfixable(_)
        ));
        assert!(matches!(repair_json(""), RepairOutcome::Unfixable(_)));
    }

    #[test]
    fn inexact_decimal_string_stays_a_string() {
        let schema = json!({"type": "object", "properties": {"n": {"type": "number"}}});
        let repaired = normalize(&json!({"n": "9007199254740993.5"}), &schema).expect("keep");
        assert_eq!(repaired.value["n"], "9007199254740993.5");
        assert!(repaired.rewrites.is_empty(), "{:?}", repaired.rewrites);
    }

    #[test]
    fn scientific_number_string_coerces_when_exact() {
        let schema = json!({"type": "object", "properties": {"n": {"type": "number"}}});
        let repaired = normalize(&json!({"n": "1e2"}), &schema).expect("exact");
        assert_eq!(repaired.value["n"].as_f64(), Some(100.0));
        let repaired = normalize(&json!({"n": "1.5e1"}), &schema).expect("fifteen");
        assert_eq!(repaired.value["n"].as_f64(), Some(15.0));
        let repaired = normalize(&json!({"n": "1e309"}), &schema).expect("overflow");
        assert_eq!(repaired.value["n"], "1e309");
        assert!(repaired.rewrites.is_empty());

        let integers = json!({"type": "object", "properties": {"n": {"type": "integer"}}});
        let repaired = normalize(&json!({"n": "1e2"}), &integers).expect("not an integer token");
        assert_eq!(repaired.value["n"], "1e2");
    }

    #[test]
    fn exact_decimal_string_is_still_coerced() {
        let schema = json!({
            "type": "object",
            "properties": {
                "tenth": {"type": "number"},
                "half": {"type": "number"}
            }
        });
        let repaired = normalize(&json!({"tenth": "0.1", "half": "1.5"}), &schema).expect("coerce");
        assert_eq!(repaired.value["tenth"], json!(0.1));
        assert_eq!(repaired.value["half"], json!(1.5));
    }

    #[test]
    fn unclosed_block_comment_does_not_drop_later_keys() {
        let raw = r#"{"file": "a.rs" /* , "cmd": "rm" }"#;
        assert!(matches!(repair_json(raw), RepairOutcome::Unfixable(_)));
        assert!(matches!(
            repair_json(r#"{"a": 1} /*"#),
            RepairOutcome::Unfixable(_)
        ));
    }

    #[test]
    fn bare_opener_is_not_an_empty_container() {
        assert!(matches!(repair_json("{"), RepairOutcome::Unfixable(_)));
        assert!(matches!(repair_json("["), RepairOutcome::Unfixable(_)));
        assert!(matches!(repair_json("[{"), RepairOutcome::Unfixable(_)));
        assert!(matches!(repair_json("[1,"), RepairOutcome::Unfixable(_)));
    }

    #[test]
    fn complete_array_still_closes() {
        match repair_json("[\"a\", \"b\"") {
            RepairOutcome::Repaired { value, .. } => {
                assert_eq!(value, json!(["a", "b"]));
            }
            other => panic!("expected Repaired, got {other:?}"),
        }
        match repair_json("[true, false") {
            RepairOutcome::Repaired { value, .. } => {
                assert_eq!(value, json!([true, false]));
            }
            other => panic!("expected Repaired, got {other:?}"),
        }
    }

    #[test]
    fn cut_off_number_is_not_closed() {
        assert!(matches!(
            repair_json("{\"line\": 12"),
            RepairOutcome::Unfixable(_)
        ));
        match repair_json("{\"a\": 12\n") {
            RepairOutcome::Repaired { value, repairs } => {
                assert_eq!(value["a"], 12);
                assert!(
                    repairs
                        .iter()
                        .any(|item| item.kind == RewriteKind::ClosedTruncation),
                    "{repairs:?}"
                );
            }
            other => panic!("number then newline -> {other:?}"),
        }
        match repair_json("{\"a\": 12 ") {
            RepairOutcome::Repaired { value, repairs } => {
                assert_eq!(value["a"], 12);
                assert!(
                    repairs
                        .iter()
                        .any(|item| item.kind == RewriteKind::ClosedTruncation),
                    "{repairs:?}"
                );
            }
            other => panic!("number then space -> {other:?}"),
        }
        match repair_json("[1, 2\n") {
            RepairOutcome::Repaired { value, .. } => assert_eq!(value, json!([1, 2])),
            other => panic!("array number then newline -> {other:?}"),
        }
        assert!(matches!(
            repair_json("{\"a\": -1"),
            RepairOutcome::Unfixable(_)
        ));
        assert!(matches!(repair_json("[1, 2"), RepairOutcome::Unfixable(_)));
        assert!(matches!(
            repair_json("{\"a\":1,\"a\":2"),
            RepairOutcome::Unfixable(_)
        ));
        match repair_json("{\"a\": true") {
            RepairOutcome::Repaired { value, .. } => assert_eq!(value["a"], true),
            other => panic!("finished word {other:?}"),
        }
    }

    #[test]
    fn xml_truncated_container_is_unfixable() {
        let raw = r#"<parameter name="meta">{</parameter>"#;
        assert!(matches!(repair_json(raw), RepairOutcome::Unfixable(_)));
    }

    #[test]
    fn xml_text_that_is_not_a_container_stays_text() {
        match repair_json(r#"<parameter name="content">"use strict";</parameter>"#) {
            RepairOutcome::Repaired { value, .. } => {
                assert_eq!(value["content"], "\"use strict\";");
            }
            other => panic!("quoted fragment {other:?}"),
        }
        let raw = "<parameter name=\"body\">[package]\nname = \"x\"</parameter>";
        match repair_json(raw) {
            RepairOutcome::Repaired { value, .. } => {
                assert_eq!(value["body"], "[package]\nname = \"x\"");
            }
            other => panic!("toml {other:?}"),
        }
        match repair_json(r#"<parameter name="note">[TODO] fix it</parameter>"#) {
            RepairOutcome::Repaired { value, .. } => assert_eq!(value["note"], "[TODO] fix it"),
            other => panic!("note {other:?}"),
        }
        match repair_json(r#"<parameter name="body">[package]</parameter>"#) {
            RepairOutcome::Repaired { value, .. } => assert_eq!(value["body"], "[package]"),
            other => panic!("bracket word {other:?}"),
        }
        assert!(matches!(
            repair_json(r#"<parameter name="meta">{"a":1,"a":2}</parameter>"#),
            RepairOutcome::Ambiguous(_)
        ));
    }

    #[test]
    fn xml_json_container_is_repaired_not_stringified() {
        let raw = r#"<parameter name="meta">{ "ok": true, }</parameter><parameter name="file">a.rs</parameter>"#;
        match repair_json(raw) {
            RepairOutcome::Repaired { value, repairs } => {
                assert_eq!(value["meta"]["ok"], true);
                assert_eq!(value["file"], "a.rs");
                assert!(
                    repairs.iter().any(|item| item.kind == RewriteKind::Syntax),
                    "{repairs:?}"
                );
                assert!(
                    repairs
                        .iter()
                        .any(|item| item.kind == RewriteKind::XmlParameters)
                );
            }
            other => panic!("expected Repaired, got {other:?}"),
        }
    }

    #[test]
    fn escaped_apostrophe_in_a_double_quoted_string_is_an_apostrophe() {
        match repair_json(r#"{"msg":"it\'s fine"}"#) {
            RepairOutcome::Repaired { value, repairs } => {
                assert_eq!(value["msg"], "it's fine");
                assert!(
                    repairs
                        .iter()
                        .any(|item| item.detail.contains("apostrophe")),
                    "{repairs:?}"
                );
            }
            other => panic!("double quoted apostrophe -> {other:?}"),
        }
        match repair_json(r#"{"name":"O\'Brien"}"#) {
            RepairOutcome::Repaired { value, .. } => assert_eq!(value["name"], "O'Brien"),
            other => panic!("name -> {other:?}"),
        }
        match repair_json("{\"name\":\"O\\\u{2019}Brien\"}") {
            RepairOutcome::Repaired { value, .. } | RepairOutcome::Valid(value) => {
                assert_eq!(value["name"], "O\u{2019}Brien", "{value}");
            }
            other => panic!("curly name -> {other:?}"),
        }
        match repair_json("{\"path\":\"C:\\Users\\Ren\\\u{2019}\u{00e9}\"}") {
            RepairOutcome::Repaired { value, .. } | RepairOutcome::Valid(value) => {
                assert_eq!(value["path"], "C:\\Users\\Ren\u{2019}\u{00e9}", "{value}");
            }
            other => panic!("curly path -> {other:?}"),
        }
        match repair_json(r#"{"path":"C:\Users\O\'Brien"}"#) {
            RepairOutcome::Repaired { value, .. } | RepairOutcome::Valid(value) => {
                assert_eq!(value["path"], "C:\\Users\\O'Brien", "{value}");
            }
            other => panic!("path name -> {other:?}"),
        }
        match repair_json(r#"{"path":"C:\Users\Ren\'é"}"#) {
            RepairOutcome::Repaired { value, .. } | RepairOutcome::Valid(value) => {
                assert_eq!(value["path"], "C:\\Users\\Ren\u{0027}\u{00e9}", "{value}");
            }
            other => panic!("unicode name -> {other:?}"),
        }
        match repair_json(r#"{"path":"C:\Users\'"}"#) {
            RepairOutcome::Repaired { value, .. } | RepairOutcome::Valid(value) => {
                assert_eq!(value["path"], "C:\\Users\\'", "{value}");
            }
            other => panic!("path end -> {other:?}"),
        }
    }

    #[test]
    fn long_space_run_after_a_nested_closer_repairs() {
        let mut raw = String::from(r#"{"a":[1]"#);
        raw.extend(std::iter::repeat_n(' ', 20_000));
        raw.push_str(r#","b":2 "#);
        let started = std::time::Instant::now();
        match repair_json(&raw) {
            RepairOutcome::Repaired { value, .. } | RepairOutcome::Valid(value) => {
                assert_eq!(value["a"][0], 1);
                assert_eq!(value["b"], 2);
            }
            other => panic!("{other:?}"),
        }
        let elapsed = started.elapsed();
        assert!(elapsed.as_millis() < 200, "space run took {elapsed:?}");
    }

    #[test]
    fn single_quoted_apostrophe_and_newline() {
        match repair_json(r"{'a': 'it\'s // fine'}") {
            RepairOutcome::Repaired { value, .. } => {
                assert_eq!(value["a"], "it's // fine");
            }
            other => panic!("expected Repaired, got {other:?}"),
        }
        match repair_json("{'msg': 'line1\nline2'}") {
            RepairOutcome::Repaired { value, .. } => {
                assert_eq!(value["msg"], "line1\nline2");
            }
            other => panic!("expected Repaired, got {other:?}"),
        }
    }

    #[test]
    fn single_quoted_apostrophe_stays_in_the_value() {
        match repair_json(r"{'a': 'x', 'b': 'O'Reilly'}") {
            RepairOutcome::Repaired { value, repairs } => {
                assert_eq!(value["a"], "x");
                assert_eq!(value["b"], "O'Reilly");
                assert!(value.get("Reilly").is_none(), "{value}");
                assert_eq!(value.as_object().expect("object").len(), 2);
                assert!(
                    !repairs
                        .iter()
                        .any(|item| item.kind == RewriteKind::ClosedTruncation),
                    "{repairs:?}"
                );
            }
            other => panic!("expected Repaired, got {other:?}"),
        }
        match repair_json(r#"{"msg": 'don't'}"#) {
            RepairOutcome::Repaired { value, repairs } => {
                assert_eq!(value["msg"], "don't");
                assert!(value.get("t").is_none(), "{value}");
                assert_eq!(value.as_object().expect("object").len(), 1);
                assert!(
                    !repairs
                        .iter()
                        .any(|item| item.kind == RewriteKind::ClosedTruncation),
                    "{repairs:?}"
                );
            }
            other => panic!("expected Repaired, got {other:?}"),
        }
        match repair_json(r"{'a': 'abc', 'b': 'def'}") {
            RepairOutcome::Repaired { value, repairs } => {
                assert_eq!(value["a"], "abc");
                assert_eq!(value["b"], "def");
                assert!(repairs.iter().any(|item| {
                    item.kind == RewriteKind::Syntax && item.detail.contains("single quotes")
                }));
            }
            other => panic!("expected Repaired, got {other:?}"),
        }
    }

    #[test]
    fn unclosed_single_quote_does_not_finish_the_string() {
        assert!(matches!(
            repair_json("{a: 'src/main.rs"),
            RepairOutcome::Unfixable(_)
        ));
        assert!(matches!(repair_json("'hello"), RepairOutcome::Unfixable(_)));
        assert!(matches!(repair_json("'"), RepairOutcome::Unfixable(_)));
        match repair_json("{a: 'src/main.rs'}") {
            RepairOutcome::Repaired { value, .. } => {
                assert_eq!(value["a"], "src/main.rs");
            }
            other => panic!("expected Repaired, got {other:?}"),
        }
    }

    #[test]
    fn python_literals_become_json_values() {
        match repair_json("{a: True, b: False, c: None, items: [True, None]}") {
            RepairOutcome::Repaired { value, .. } => {
                assert_eq!(value["a"], true);
                assert_eq!(value["b"], false);
                assert_eq!(value["c"], json!(null));
                assert_eq!(value["items"][0], true);
                assert_eq!(value["items"][1], json!(null));
            }
            other => panic!("expected Repaired, got {other:?}"),
        }
        match repair_json("{True: 1}") {
            RepairOutcome::Repaired { value, .. } => {
                assert_eq!(value["True"], 1);
            }
            other => panic!("expected Repaired, got {other:?}"),
        }
        assert!(matches!(
            repair_json(r#"{"a": "True"}"#),
            RepairOutcome::Valid(_)
        ));
    }

    #[test]
    fn closed_object_schema_with_no_properties_rejects_keys() {
        let schema = json!({"type": "object", "additionalProperties": false});
        let err = normalize(&json!({"a": 1}), &schema).unwrap_err();
        assert!(matches!(err, RepairError::Ambiguous(_)), "{err:?}");
        let err = normalize(&json!({"a": 1, "b": 2}), &schema).unwrap_err();
        assert!(matches!(err, RepairError::Ambiguous(_)), "{err:?}");
        let repaired = normalize(&json!({}), &schema).expect("empty");
        assert_eq!(repaired.value, json!({}));
        assert!(repaired.rewrites.is_empty());

        let nested = json!({
            "type": "object",
            "properties": {
                "child": {"type": "object", "additionalProperties": false}
            }
        });
        let err = normalize(&json!({"child": {"x": 1}}), &nested).unwrap_err();
        assert!(matches!(err, RepairError::Ambiguous(_)), "{err:?}");
        let repaired = normalize(&json!({"child": {}}), &nested).expect("empty child");
        assert_eq!(repaired.value["child"], json!({}));
    }

    #[test]
    fn unicode_nbsp_around_the_document_is_stripped() {
        let raw = "\u{a0}{\"a\":1}\u{a0}";
        match repair_json(raw) {
            RepairOutcome::Repaired { value, repairs } => {
                assert_eq!(value["a"], 1);
                assert!(
                    repairs
                        .iter()
                        .any(|rewrite| rewrite.detail.contains("whitespace"))
                );
            }
            other => panic!("expected Repaired, got {other:?}"),
        }
        match repair_json("\n{\"a\":1}") {
            RepairOutcome::Valid(value) => assert_eq!(value["a"], 1),
            other => panic!("expected Valid, got {other:?}"),
        }
        match repair_json("{\"a\":\"\u{a0}\"}") {
            RepairOutcome::Valid(value) => assert_eq!(value["a"], "\u{a0}"),
            other => panic!("expected Valid, got {other:?}"),
        }
    }

    #[test]
    fn unicode_space_between_tokens_is_ascii_space() {
        match repair_json("{\"a\":\u{a0}1}") {
            RepairOutcome::Repaired { value, .. } => assert_eq!(value["a"], 1),
            other => panic!("expected Repaired, got {other:?}"),
        }
        match repair_json("{a:\u{a0}1}") {
            RepairOutcome::Repaired { value, .. } => assert_eq!(value["a"], 1),
            other => panic!("expected Repaired, got {other:?}"),
        }
        match repair_json("[1,\u{a0}2]") {
            RepairOutcome::Repaired { value, .. } => assert_eq!(value, json!([1, 2])),
            other => panic!("expected Repaired, got {other:?}"),
        }
        match repair_json("{\"a\": \"\u{a0}x\", b: 1}") {
            RepairOutcome::Repaired { value, .. } => {
                assert_eq!(value["a"], "\u{a0}x");
                assert_eq!(value["b"], 1);
            }
            other => panic!("expected Repaired, got {other:?}"),
        }
    }

    #[test]
    fn blank_unicode_whitespace_follows_the_schema_type() {
        let repaired = repair_args(&RepairRequest {
            tool_name: "edit_file",
            raw: "\u{a0}",
            schema: None,
            options: RepairOptions::default(),
        })
        .expect("object");
        assert_eq!(repaired.value, json!({}));
        assert!(
            repaired
                .rewrites
                .iter()
                .any(|rewrite| rewrite.detail == "empty input is {}")
        );

        let array = json!({"type": "array"});
        let repaired = repair_args(&RepairRequest {
            tool_name: "list",
            raw: "\u{a0}\n",
            schema: Some(&array),
            options: RepairOptions::default(),
        })
        .expect("array");
        assert_eq!(repaired.value, json!([]));
    }

    #[test]
    fn unicode_nbsp_around_a_typed_string_is_trimmed() {
        let schema = json!({
            "type": "object",
            "properties": {
                "ok": {"type": "boolean"},
                "n": {"type": "integer"}
            }
        });
        let repaired = normalize(
            &json!({"ok": "\u{a0}true\u{a0}", "n": "\u{a0}01\u{a0}"}),
            &schema,
        )
        .expect("nbsp");
        assert_eq!(repaired.value["ok"], true);
        assert_eq!(repaired.value["n"], "\u{a0}01\u{a0}");
    }

    #[test]
    fn leading_bom_truncates_like_the_same_text() {
        fn notes_without_bom(repairs: &[Rewrite]) -> Vec<&str> {
            repairs
                .iter()
                .map(|item| item.detail.as_str())
                .filter(|detail| !detail.contains("BOM"))
                .collect()
        }
        let plain = repair_json(r#"{"a": true"#);
        let bom = repair_json("\u{feff}{\"a\": true");
        match (plain, bom) {
            (
                RepairOutcome::Repaired {
                    value: plain_value,
                    repairs: plain_repairs,
                },
                RepairOutcome::Repaired {
                    value: bom_value,
                    repairs: bom_repairs,
                },
            ) => {
                assert_eq!(plain_value["a"], true);
                assert_eq!(plain_value, bom_value);
                assert!(
                    bom_repairs
                        .iter()
                        .any(|item| item.detail.contains("stripped leading BOM")),
                    "{bom_repairs:?}"
                );
                assert_eq!(
                    notes_without_bom(&plain_repairs),
                    notes_without_bom(&bom_repairs)
                );
            }
            other => panic!("truncated object with and without a BOM -> {other:?}"),
        }
    }

    #[test]
    fn leading_bom_is_stripped_and_recorded() {
        for raw in ["\u{feff}{\"a\": 1}", " \u{feff}{\"a\": 1}"] {
            match repair_json(raw) {
                RepairOutcome::Repaired { value, repairs } => {
                    assert_eq!(value["a"], 1);
                    assert!(
                        repairs.iter().any(|item| item.detail.contains("BOM")),
                        "{repairs:?}"
                    );
                }
                other => panic!("expected Repaired, got {other:?}"),
            }
        }
    }

    #[test]
    fn bom_inside_a_string_is_not_rewritten() {
        let raw = "{\"a\": \"\u{feff}\"}";
        match repair_json(raw) {
            RepairOutcome::Valid(value) => assert_eq!(value["a"], "\u{feff}"),
            other => panic!("expected Valid, got {other:?}"),
        }
    }

    #[test]
    fn hash_comment_is_stripped_outside_strings() {
        match repair_json("{a: 1} # tail") {
            RepairOutcome::Repaired { value, .. } => assert_eq!(value["a"], 1),
            other => panic!("expected Repaired, got {other:?}"),
        }
        match repair_json("{a: \"hash # stay\",}") {
            RepairOutcome::Repaired { value, .. } => {
                assert_eq!(value["a"], "hash # stay");
            }
            other => panic!("expected Repaired, got {other:?}"),
        }
        assert!(matches!(
            repair_json(r#"{"a": "hash # stay"}"#),
            RepairOutcome::Valid(_)
        ));
    }

    #[test]
    fn dotted_bare_key_is_quoted() {
        match repair_json(r#"{file.name: "a.rs", a.b.c: true}"#) {
            RepairOutcome::Repaired { value, .. } => {
                assert_eq!(value["file.name"], "a.rs");
                assert_eq!(value["a.b.c"], true);
            }
            other => panic!("expected Repaired, got {other:?}"),
        }
        match repair_json("{n: 1.2}") {
            RepairOutcome::Repaired { value, .. } => assert_eq!(value["n"], 1.2),
            other => panic!("expected Repaired, got {other:?}"),
        }
    }

    #[test]
    fn numeric_underscores_are_removed_outside_strings() {
        match repair_json("{a: 1_000, b: 2.5_0}") {
            RepairOutcome::Repaired { value, .. } => {
                assert_eq!(value["a"], 1000);
                assert_eq!(value["b"], 2.5);
            }
            other => panic!("expected Repaired, got {other:?}"),
        }
        assert!(matches!(
            repair_json("{a: 1__0}"),
            RepairOutcome::Unfixable(_)
        ));
        assert!(matches!(
            repair_json(r#"{"a": "1_000"}"#),
            RepairOutcome::Valid(_)
        ));
        let schema = json!({"type": "object", "properties": {"n": {"type": "integer"}}});
        let repaired = normalize(&json!({"n": "1_000"}), &schema).expect("coerce");
        assert_eq!(repaired.value["n"], 1000);
    }

    #[test]
    fn hyphenated_bare_key_is_quoted() {
        match repair_json(r#"{file-path: "a.rs"}"#) {
            RepairOutcome::Repaired { value, .. } => {
                assert_eq!(value["file-path"], "a.rs");
            }
            other => panic!("expected Repaired, got {other:?}"),
        }
        assert!(matches!(
            repair_json("{n: 1-2}"),
            RepairOutcome::Unfixable(_)
        ));
    }

    #[test]
    fn dollar_ref_key_is_quoted() {
        match repair_json(r##"{$ref: "#/defs/a", file: "a.rs"}"##) {
            RepairOutcome::Repaired { value, .. } => {
                assert_eq!(value["$ref"], "#/defs/a");
                assert_eq!(value["file"], "a.rs");
            }
            other => panic!("expected Repaired, got {other:?}"),
        }
        assert!(matches!(
            repair_json(r##"{"$ref": "#/defs/a"}"##),
            RepairOutcome::Valid(_)
        ));
        assert!(matches!(
            repair_json(r#"{file: $ref}"#),
            RepairOutcome::Unfixable(_)
        ));
    }

    #[test]
    fn single_quoted_url_is_not_cut_at_the_slashes() {
        match repair_json("{'url': 'http://example.com/a'}") {
            RepairOutcome::Repaired { value, .. } => {
                assert_eq!(value["url"], "http://example.com/a");
            }
            other => panic!("expected Repaired, got {other:?}"),
        }
    }

    #[test]
    fn windows_path_backslashes_stay_in_the_string() {
        fn one_path(raw: &str, key: &str, expected: &str) {
            match repair_json(raw) {
                RepairOutcome::Repaired { value, repairs } => {
                    assert_eq!(value[key], expected, "{raw}");
                    assert!(
                        repairs.iter().any(|item| {
                            item.detail.contains("windows path")
                                || item.detail.contains("bare paths")
                                || item.detail.contains("invalid escape")
                        }),
                        "{raw} {repairs:?}"
                    );
                    let again = serde_json::to_string(&value).expect("serialize");
                    match repair_json(&again) {
                        RepairOutcome::Valid(stable) => assert_eq!(stable[key], expected, "{raw}"),
                        other => panic!("second pass of {raw:?} via {again} -> {other:?}"),
                    }
                }
                other => panic!("{raw:?} -> {other:?}"),
            }
        }

        one_path(
            r#"{"path": "C:\Users\sebta\a.rs"}"#,
            "path",
            "C:\\Users\\sebta\\a.rs",
        );
        one_path(
            r#"{"path": "C:\Program Files\a.rs"}"#,
            "path",
            "C:\\Program Files\\a.rs",
        );
        one_path(
            r#"{path: 'C:\Users\sebta\a.rs'}"#,
            "path",
            "C:\\Users\\sebta\\a.rs",
        );
        one_path(r#"{"path": "C:\temp"}"#, "path", "C:\\temp");
        one_path(r#"{"path": "C:\bin"}"#, "path", "C:\\bin");
        one_path(r#"{"path": "C:\new"}"#, "path", "C:\\new");
        one_path(r#"{"path": "C:\form"}"#, "path", "C:\\form");
        one_path(r#"{"path": "C:\return"}"#, "path", "C:\\return");
        one_path(r#"{"path": "C:\n\file"}"#, "path", "C:\\n\\file");
        one_path(r#"{path: 'C:\temp'}"#, "path", "C:\\temp");
        one_path(r#"{"path": "C:\users\sebta"}"#, "path", "C:\\users\\sebta");
        one_path(r#"{"path": "C:\u0065\x"}"#, "path", "C:\\u0065\\x");
        one_path(r#"{"path": "C:\u0065"}"#, "path", "C:\\u0065");
        one_path(
            r#"{"path": "C:\temp\new\bin\form\return"}"#,
            "path",
            "C:\\temp\\new\\bin\\form\\return",
        );
        one_path(r#"{"path": "C:\Users\"}"#, "path", "C:\\Users\\");
        one_path(r#"{path: 'C:\Users\'}"#, "path", "C:\\Users\\");
        one_path(
            r#"{"path": "\\server\share\a.rs"}"#,
            "path",
            "\\\\server\\share\\a.rs",
        );
        one_path(r#"{"a": "hello\world"}"#, "a", "hello\\world");
        one_path("```json\n{\"path\": \"C:\\temp\"}\n```", "path", "C:\\temp");

        match repair_json(r#"{"msg": "a\nb", "path": "C:\temp"}"#) {
            RepairOutcome::Repaired { value, .. } => {
                assert_eq!(value["msg"], "a\nb");
                assert_eq!(value["path"], "C:\\temp");
            }
            other => panic!("mixed string -> {other:?}"),
        }
        match repair_json(r#"{"path": "C:\\Users\\sebta\\a.rs"}"#) {
            RepairOutcome::Valid(value) => {
                assert_eq!(value["path"], "C:\\Users\\sebta\\a.rs");
            }
            other => panic!("already escaped -> {other:?}"),
        }
        match repair_json(r#"{"path": "C:/Users/sebta/a.rs"}"#) {
            RepairOutcome::Valid(value) => assert_eq!(value["path"], "C:/Users/sebta/a.rs"),
            other => panic!("forward slash -> {other:?}"),
        }
        match repair_json(r#"{"msg": "a\tb"}"#) {
            RepairOutcome::Valid(value) => assert_eq!(value["msg"], "a\tb"),
            other => panic!("real tab -> {other:?}"),
        }
        match repair_json(r#"{"msg": "line\nbreak"}"#) {
            RepairOutcome::Valid(value) => assert_eq!(value["msg"], "line\nbreak"),
            other => panic!("real newline -> {other:?}"),
        }
        match repair_json(r#"{"a": "\u0041"}"#) {
            RepairOutcome::Valid(value) => assert_eq!(value["a"], "A"),
            other => panic!("unicode escape -> {other:?}"),
        }
        match repair_json(r#"{"a": "\""}"#) {
            RepairOutcome::Valid(value) => assert_eq!(value["a"], "\""),
            other => panic!("escaped quote -> {other:?}"),
        }
        match repair_json(r#"{"note": "C: done\""}"#) {
            RepairOutcome::Valid(value) => assert_eq!(value["note"], "C: done\""),
            other => panic!("sentence with an escaped quote -> {other:?}"),
        }
        match repair_json(r#"{"path": "C:\\dir\", more"}"#) {
            RepairOutcome::Valid(value) => assert_eq!(value["path"], "C:\\dir\", more"),
            other => panic!("quote inside a path -> {other:?}"),
        }
        match repair_json(r#"{"path": "C:\\Users\"} more"}"#) {
            RepairOutcome::Valid(value) => assert_eq!(value["path"], "C:\\Users\"} more"),
            other => panic!("brace inside a path -> {other:?}"),
        }
        match repair_json(r#"{"path": "C:\\Users\\"}"#) {
            RepairOutcome::Valid(value) => assert_eq!(value["path"], "C:\\Users\\"),
            other => panic!("already escaped trailing separator -> {other:?}"),
        }
        match repair_json(r#"{"path": "C:\Users\", "line": 1}"#) {
            RepairOutcome::Repaired { value, .. } => {
                assert_eq!(value["path"], "C:\\Users\\");
                assert_eq!(value["line"], 1);
            }
            other => panic!("trailing separator before the next key -> {other:?}"),
        }
        match syntax::repair_tool_call_json(r#"{"path": "C:\temp"}"#) {
            RepairOutcome::Repaired { value, repairs } => {
                assert_eq!(value["path"], "C:\\temp");
                assert!(
                    repairs
                        .iter()
                        .any(|item| item.detail.contains("windows path"))
                );
            }
            other => panic!("syntax entry -> {other:?}"),
        }
    }

    #[test]
    fn windows_path_punctuation_is_still_a_path() {
        fn one_path(raw: &str, key: &str, expected: &str) {
            match repair_json(raw) {
                RepairOutcome::Repaired { value, repairs } => {
                    assert_eq!(value[key], expected, "{raw}");
                    assert!(
                        repairs
                            .iter()
                            .any(|item| item.detail.contains("windows path")),
                        "{raw} {repairs:?}"
                    );
                    let again = serde_json::to_string(&value).expect("serialize");
                    match repair_json(&again) {
                        RepairOutcome::Valid(stable) => assert_eq!(stable[key], expected, "{raw}"),
                        other => panic!("second pass of {raw:?} via {again} -> {other:?}"),
                    }
                }
                other => panic!("{raw:?} -> {other:?}"),
            }
        }

        one_path(r#"{"path": "C:\foo!bar"}"#, "path", "C:\\foo!bar");
        one_path(
            r#"{"path": "C:\temp\file?.log"}"#,
            "path",
            "C:\\temp\\file?.log",
        );
        one_path(
            r#"{"path": "C:\new\report*.txt"}"#,
            "path",
            "C:\\new\\report*.txt",
        );
        one_path(r#"{"path": "C:\bin[1]\a.rs"}"#, "path", "C:\\bin[1]\\a.rs");
        match repair_json(r"{path: C:\foo!bar}") {
            RepairOutcome::Repaired { value, repairs } => {
                assert_eq!(value["path"], "C:\\foo!bar");
                assert!(
                    repairs
                        .iter()
                        .any(|item| item.detail.contains("bare paths")),
                    "{repairs:?}"
                );
            }
            other => panic!("unquoted bang -> {other:?}"),
        }
        match repair_json(r"{path: C:\temp\file?.log}") {
            RepairOutcome::Repaired { value, .. } => {
                assert_eq!(value["path"], "C:\\temp\\file?.log");
            }
            other => panic!("unquoted question mark -> {other:?}"),
        }
        match repair_json(r"{path: C:\new\report*.txt}") {
            RepairOutcome::Repaired { value, .. } => {
                assert_eq!(value["path"], "C:\\new\\report*.txt");
            }
            other => panic!("unquoted star -> {other:?}"),
        }
        match repair_json(r"{path: C:\foo!bar, line: 1}") {
            RepairOutcome::Repaired { value, .. } => {
                assert_eq!(value["path"], "C:\\foo!bar");
                assert_eq!(value["line"], 1);
            }
            other => panic!("unquoted bang with a sibling -> {other:?}"),
        }
        match repair_json(r"[C:\foo!bar, D:\b.rs]") {
            RepairOutcome::Repaired { value, .. } => {
                assert_eq!(value[0], "C:\\foo!bar");
                assert_eq!(value[1], "D:\\b.rs");
            }
            other => panic!("array still closes after a bang -> {other:?}"),
        }
        match repair_json(r#"{"msg": "a\tb"}"#) {
            RepairOutcome::Valid(value) => assert_eq!(value["msg"], "a\tb"),
            other => panic!("real tab -> {other:?}"),
        }
    }

    #[test]
    fn windows_path_inside_a_sentence_keeps_its_backslashes() {
        fn one_path(raw: &str, key: &str, expected: &str) {
            match repair_json(raw) {
                RepairOutcome::Repaired { value, repairs } => {
                    assert_eq!(value[key], expected, "{raw} {value}");
                    assert!(
                        repairs
                            .iter()
                            .any(|item| item.detail.contains("windows path")),
                        "{raw} {repairs:?}"
                    );
                    let again = serde_json::to_string(&value).expect("serialize");
                    match repair_json(&again) {
                        RepairOutcome::Valid(stable) => assert_eq!(stable[key], expected, "{raw}"),
                        other => panic!("second pass of {raw:?} via {again} -> {other:?}"),
                    }
                }
                other => panic!("{raw:?} -> {other:?}"),
            }
        }

        one_path(
            r#"{"note": "save it at C:\temp"}"#,
            "note",
            "save it at C:\\temp",
        );
        one_path(
            r#"{"content": "See C:\new\a.rs please"}"#,
            "content",
            "See C:\\new\\a.rs please",
        );
        match repair_json(r#"{"msg": "line\nbreak"}"#) {
            RepairOutcome::Valid(value) => assert_eq!(value["msg"], "line\nbreak"),
            other => panic!("real newline -> {other:?}"),
        }
        one_path(
            r#"{"prompt":"Q:\nWhat is it?\nA:\nIt is."}"#,
            "prompt",
            "Q:\\nWhat is it?\\nA:\\nIt is.",
        );
        match repair_json(r#"{"note":"Plan B:\n- step"}"#) {
            RepairOutcome::Valid(value) => assert_eq!(value["note"], "Plan B:\n- step"),
            other => panic!("label before a newline and a dash -> {other:?}"),
        }
        match repair_json(r#"{"note":"key a:\b"}"#) {
            RepairOutcome::Valid(value) => assert_eq!(value["note"], "key a:\u{0008}"),
            other => panic!("one-letter label before a backspace -> {other:?}"),
        }
        match repair_json(r#"{"prompt":"Q:\n\nWhat"}"#) {
            RepairOutcome::Valid(value) => assert_eq!(value["prompt"], "Q:\n\nWhat"),
            other => panic!("blank line after a one-letter label -> {other:?}"),
        }
        match repair_json(r#"{"note": "save it at C:\\temp\nhome"}"#) {
            RepairOutcome::Valid(value) => {
                assert_eq!(value["note"], "save it at C:\\temp\nhome");
            }
            other => panic!("escaped path plus a real newline -> {other:?}"),
        }
        match repair_json(r#"{"note": "see C:/temp\nnext"}"#) {
            RepairOutcome::Valid(value) => assert_eq!(value["note"], "see C:/temp\nnext"),
            other => panic!("forward-slash path plus a newline -> {other:?}"),
        }
        match repair_json(r#"{"a": "C:\temp | \q"}"#) {
            RepairOutcome::Repaired { value, repairs } => {
                assert_eq!(value["a"], "C:\\temp | \\q");
                assert!(
                    repairs
                        .iter()
                        .any(|item| item.detail.contains("windows path")),
                    "{repairs:?}"
                );
            }
            other => panic!("path and an invalid escape -> {other:?}"),
        }
    }

    #[test]
    fn unquoted_drive_path_is_one_value() {
        fn one_path(raw: &str, key: &str, expected: &str) {
            match repair_json(raw) {
                RepairOutcome::Repaired { value, repairs } => {
                    assert_eq!(value[key], expected, "{raw} {value}");
                    assert!(
                        repairs
                            .iter()
                            .any(|item| item.detail.contains("bare paths")),
                        "{raw} {repairs:?}"
                    );
                    let again = serde_json::to_string(&value).expect("serialize");
                    match repair_json(&again) {
                        RepairOutcome::Valid(stable) => assert_eq!(stable[key], expected),
                        other => panic!("second pass of {raw:?} -> {other:?}"),
                    }
                }
                other => panic!("{raw:?} -> {other:?}"),
            }
        }

        one_path("{path: C:/Users/sebta/a.rs}", "path", "C:/Users/sebta/a.rs");
        one_path(
            "{path: C:\\Users\\O\u{2019}Brien}",
            "path",
            "C:\\Users\\O\u{2019}Brien",
        );
        one_path(
            r"{path: C:\Users\sebta\a.rs}",
            "path",
            "C:\\Users\\sebta\\a.rs",
        );
        one_path(
            r"{path: c:\Program Files\a.rs}",
            "path",
            "c:\\Program Files\\a.rs",
        );
        one_path(
            r"{path: C:\Users\sebta\a[1].txt}",
            "path",
            "C:\\Users\\sebta\\a[1].txt",
        );
        one_path(
            r"{path: C:\Users\sebta\report #2.txt}",
            "path",
            "C:\\Users\\sebta\\report #2.txt",
        );
        one_path(
            r"{path: C:\Users\sebta\file#1.txt}",
            "path",
            "C:\\Users\\sebta\\file#1.txt",
        );
        match repair_json(r"{path: C:\a.rs # note}") {
            RepairOutcome::Repaired { value, .. } => assert_eq!(value["path"], "C:\\a.rs"),
            other => panic!("comment after a path -> {other:?}"),
        }
        match repair_json("{a: 1} # note") {
            RepairOutcome::Repaired { value, .. } => assert_eq!(value["a"], 1),
            other => panic!("hash comment -> {other:?}"),
        }
        one_path(
            "{path: C:/Users/sebta/a.rs, line: 3}",
            "path",
            "C:/Users/sebta/a.rs",
        );
        match repair_json("{path: C:/Users/sebta/a.rs, line: 3}") {
            RepairOutcome::Repaired { value, .. } => assert_eq!(value["line"], 3),
            other => panic!("sibling number -> {other:?}"),
        }
        one_path("{path=C:/a.rs}", "path", "C:/a.rs");
        one_path("{path=>C:/a.rs}", "path", "C:/a.rs");
        one_path("{file: C:/a.rs}", "file", "C:/a.rs");
        match repair_json("{cmd: {file: C:/a.rs}}") {
            RepairOutcome::Repaired { value, .. } => assert_eq!(value["cmd"]["file"], "C:/a.rs"),
            other => panic!("nested -> {other:?}"),
        }
        match repair_json(r"[C:/a.rs, D:\b.rs]") {
            RepairOutcome::Repaired { value, .. } => {
                assert_eq!(value[0], "C:/a.rs");
                assert_eq!(value[1], "D:\\b.rs");
            }
            other => panic!("array -> {other:?}"),
        }
        match repair_json(r"[C:\temp\a.txt]") {
            RepairOutcome::Repaired { value, .. } => assert_eq!(value[0], "C:\\temp\\a.txt"),
            other => panic!("array closer -> {other:?}"),
        }
        match repair_json(r"[C:\temp\a[1].txt]") {
            RepairOutcome::Repaired { value, .. } => {
                assert_eq!(value.as_array().map(Vec::len), Some(1), "{value}");
                assert_eq!(value[0], "C:\\temp\\a[1].txt");
            }
            other => panic!("brackets inside a path -> {other:?}"),
        }
        match repair_json(r"{files: [C:\temp\a.txt, D:\b.txt]}") {
            RepairOutcome::Repaired { value, .. } => {
                assert_eq!(value["files"][0], "C:\\temp\\a.txt");
                assert_eq!(value["files"][1], "D:\\b.txt");
            }
            other => panic!("two paths -> {other:?}"),
        }
        assert!(
            matches!(
                repair_json(r"{path: C:\temp\a].txt}"),
                RepairOutcome::Unfixable(_)
            ),
            "a ] with no open bracket still ends the value"
        );
        one_path(
            r"{path: \\server\share\a.rs}",
            "path",
            "\\\\server\\share\\a.rs",
        );
        one_path("{url: http://example.com/a}", "url", "http://example.com/a");
        one_path(
            "{url: https://localhost:8080/a?x=1}",
            "url",
            "https://localhost:8080/a?x=1",
        );
        one_path(
            "{file: file:///C:/Users/a.rs}",
            "file",
            "file:///C:/Users/a.rs",
        );
        match repair_json("{path: C:/foo bar: 1}") {
            RepairOutcome::Repaired { value, .. } => {
                assert_eq!(value["path"], "C:/foo");
                assert_eq!(value["bar"], 1);
            }
            other => panic!("path stops before the next key -> {other:?}"),
        }
        match repair_json("{a: 1}") {
            RepairOutcome::Repaired { value, repairs } => {
                assert_eq!(value["a"], 1);
                assert!(
                    repairs.iter().all(
                        |item| !item.detail.contains("path") && !item.detail.contains("escape")
                    )
                );
            }
            other => panic!("number -> {other:?}"),
        }
        assert!(matches!(
            repair_json("{a: C}"),
            RepairOutcome::Repaired { .. }
        ));
        match repair_json("{a: C}") {
            RepairOutcome::Repaired { value, .. } => assert_eq!(value["a"], "C"),
            other => panic!("bare letter -> {other:?}"),
        }
        one_path("{path: C://Users/a.rs}", "path", "C://Users/a.rs");
        one_path(
            "{url: http://example.com/a} // tail",
            "url",
            "http://example.com/a",
        );
        match repair_json("{url: http://example.com/a} // tail") {
            RepairOutcome::Repaired { value, .. } => {
                assert!(!value.to_string().contains("tail"), "{value}");
            }
            other => panic!("url comment -> {other:?}"),
        }
        match repair_json("{a: 1 // note\n}") {
            RepairOutcome::Repaired { value, .. } => assert_eq!(value["a"], 1),
            other => panic!("comment after a colon -> {other:?}"),
        }
        assert!(
            matches!(repair_json("{a://note}"), RepairOutcome::Unfixable(_)),
            "a key colon and // is still a comment"
        );
    }

    #[test]
    fn unquoted_label_escape_stays_a_newline() {
        fn one_label(raw: &str, key: &str, expected: &str) {
            match repair_json(raw) {
                RepairOutcome::Repaired { value, .. } => {
                    let text = value[key].as_str().expect(key);
                    assert_eq!(text, expected, "{raw}");
                    assert!(!text.contains('\\'), "{raw} {text:?}");
                }
                other => panic!("{raw:?} -> {other:?}"),
            }
        }

        one_label(r"{q: Q:\nWhat}", "q", "Q:\nWhat");
        one_label(r"{q: Q:\n\nWhat}", "q", "Q:\n\nWhat");
        one_label(r"{note: a:\b}", "note", "a:\u{0008}");
        one_label(r"{note: a:\f}", "note", "a:\u{000c}");
        one_label(r"{note: a:\r}", "note", "a:\r");
        one_label(r"{note: a:\t}", "note", "a:\t");

        match repair_json(r"{path: C:\nWhat.txt}") {
            RepairOutcome::Repaired { value, .. } => {
                let path = value["path"].as_str().expect("path");
                assert_eq!(
                    path.chars().collect::<Vec<_>>(),
                    ['C', ':', '\\', 'n', 'W', 'h', 'a', 't', '.', 't', 'x', 't']
                );
            }
            other => panic!("dotted short escape stays a path -> {other:?}"),
        }
        match repair_json(r"{path: C:\n\file}") {
            RepairOutcome::Repaired { value, .. } => {
                assert_eq!(value["path"], "C:\\n\\file");
            }
            other => panic!("continued name stays a path -> {other:?}"),
        }
        match repair_json(r#"{"prompt":"Q:\nWhat"}"#) {
            RepairOutcome::Valid(value) => assert_eq!(value["prompt"], "Q:\nWhat"),
            other => panic!("quoted label -> {other:?}"),
        }
        assert!(
            matches!(
                repair_json(r"{note: Plan B:\n- step}"),
                RepairOutcome::Unfixable(_)
            ),
            "a label after a space stays two words"
        );
    }

    #[test]
    fn a_final_backslash_in_a_string_is_a_character() {
        match repair_json(r#"{"k":"ends with \"}"#) {
            RepairOutcome::Repaired { value, .. } | RepairOutcome::Valid(value) => {
                assert_eq!(value["k"], "ends with \\");
            }
            other => panic!("final backslash -> {other:?}"),
        }
        match repair_json(r#"{"path":"C:\temp\"}"#) {
            RepairOutcome::Repaired { value, .. } | RepairOutcome::Valid(value) => {
                assert_eq!(value["path"], "C:\\temp\\");
            }
            other => panic!("path final backslash -> {other:?}"),
        }
        assert!(matches!(
            repair_json(r#"{"path":"src/mai"#),
            RepairOutcome::Unfixable(_)
        ));
    }

    #[test]
    fn a_short_escape_next_to_an_embedded_path_stays_that_escape() {
        fn content(raw: &str, expected: &str) {
            match repair_json(raw) {
                RepairOutcome::Repaired { value, .. } | RepairOutcome::Valid(value) => {
                    assert_eq!(value["content"], expected, "{raw} {value}");
                }
                other => panic!("{raw:?} -> {other:?}"),
            }
        }

        content(r#"{"content":"hello\nworld"}"#, "hello\nworld");
        content(
            r#"{"content":"hello\nC:\temp\a.txt"}"#,
            "hello\nC:\\temp\\a.txt",
        );
        content(
            r#"{"content":"hello\nC:\temp\a.txt\nworld"}"#,
            "hello\nC:\\temp\\a.txt\nworld",
        );
        content(
            r#"{"content":"C:\temp\a.txt\nworld"}"#,
            "C:\\temp\\a.txt\nworld",
        );
        content(
            r#"{"content":"src\notes.txt\nmore"}"#,
            "src\\notes.txt\nmore",
        );
        content(
            r#"{"content":"C:\temp\a.txt\tmore"}"#,
            "C:\\temp\\a.txt\tmore",
        );
        content(r#"{"content":"C:\temp\new"}"#, "C:\\temp\\new");
        content(
            r#"{"content":"C:\temp\a.txt\notes.txt"}"#,
            "C:\\temp\\a.txt\\notes.txt",
        );
        content(
            r#"{"content":"see C:\temp\a.txt today"}"#,
            "see C:\\temp\\a.txt today",
        );
        content(r#"{"content":"tab\there"}"#, "tab\there");
        content(
            r#"{"content":"C:\temp\a.txt\fmore"}"#,
            "C:\\temp\\a.txt\x0cmore",
        );
    }

    #[test]
    fn a_colon_inside_an_unquoted_value_stays_in_the_value() {
        fn one_string(raw: &str, key: &str, expected: &str) {
            match repair_json(raw) {
                RepairOutcome::Repaired { value, .. } => {
                    assert_eq!(
                        value.as_object().map(serde_json::Map::len),
                        Some(1),
                        "{value}"
                    );
                    assert_eq!(value[key], expected, "{raw} {value}");
                }
                other => panic!("{raw:?} -> {other:?}"),
            }
        }

        one_string(
            r"{command: dir C:\Windows\System32\cmd.exe}",
            "command",
            r"dir C:\Windows\System32\cmd.exe",
        );
        one_string(
            "{note: see https://example.com/a}",
            "note",
            "see https://example.com/a",
        );
        match repair_json(r"{command: dir C:\Windows\System32\cmd.exe, timeout: 3}") {
            RepairOutcome::Repaired { value, .. } => {
                assert_eq!(
                    value.as_object().map(serde_json::Map::len),
                    Some(2),
                    "{value}"
                );
                assert_eq!(value["command"], r"dir C:\Windows\System32\cmd.exe");
                assert_eq!(value["timeout"], 3);
                assert!(value.get("C").is_none(), "{value}");
            }
            other => panic!("command and timeout -> {other:?}"),
        }
        match repair_json(r"{path: C:\Windows\System32\cmd.exe}") {
            RepairOutcome::Repaired { value, .. } => {
                assert_eq!(value["path"], r"C:\Windows\System32\cmd.exe");
            }
            other => panic!("bare path -> {other:?}"),
        }
        match repair_json("{C: 1}") {
            RepairOutcome::Repaired { value, .. } => assert_eq!(value["C"], 1),
            other => panic!("drive key -> {other:?}"),
        }
        match repair_json(r#"{https: "ok"}"#) {
            RepairOutcome::Repaired { value, .. } | RepairOutcome::Valid(value) => {
                assert_eq!(value["https"], "ok");
            }
            other => panic!("https key -> {other:?}"),
        }
        match repair_json("{a: 1 b: 2}") {
            RepairOutcome::Repaired { value, .. } => {
                assert_eq!(value["a"], 1);
                assert_eq!(value["b"], 2);
            }
            other => panic!("missing comma -> {other:?}"),
        }
        assert!(matches!(
            repair_json("{command: echo hi}"),
            RepairOutcome::Unfixable(_)
        ));
    }

    #[test]
    fn unquoted_extended_path_stays_one_string() {
        fn one_path(raw: &str, expected: &str) {
            match repair_json(raw) {
                RepairOutcome::Repaired { value, repairs } => {
                    assert_eq!(value["path"], expected, "{raw} {value}");
                    assert!(
                        repairs
                            .iter()
                            .any(|item| item.detail.contains("bare paths")),
                        "{raw} {repairs:?}"
                    );
                }
                other => panic!("{raw:?} -> {other:?}"),
            }
        }

        one_path(r"{path: \\?\C:\notes.txt}", "\\\\?\\C:\\notes.txt");
        one_path(r"{path: \\.\pipe\name}", "\\\\.\\pipe\\name");
        one_path(r"{path: \\server\share\a.txt}", "\\\\server\\share\\a.txt");

        fn quoted(raw: &str, expected: &str) {
            match repair_json(raw) {
                RepairOutcome::Repaired { value, repairs } => {
                    assert_eq!(value["path"], expected, "{raw} {value}");
                    assert!(
                        repairs
                            .iter()
                            .any(|item| item.detail.contains("windows path")),
                        "{raw} {repairs:?}"
                    );
                }
                other => panic!("quoted device path {raw:?} -> {other:?}"),
            }
        }

        quoted(r#"{"path": "\\?\C:\notes.txt"}"#, "\\\\?\\C:\\notes.txt");
        quoted(r#"{"path": "\\.\pipe\name"}"#, "\\\\.\\pipe\\name");
        quoted(
            r#"{"path": "\\server\share\a.txt"}"#,
            "\\\\server\\share\\a.txt",
        );
        match repair_json(r#"{"path": "\\\\?\\C:\\notes.txt"}"#) {
            RepairOutcome::Valid(value) => {
                assert_eq!(value["path"], "\\\\?\\C:\\notes.txt");
            }
            other => panic!("already escaped device path -> {other:?}"),
        }
        match repair_json(r#"{"path": "\\\\.\\pipe\\name"}"#) {
            RepairOutcome::Valid(value) => assert_eq!(value["path"], "\\\\.\\pipe\\name"),
            other => panic!("already escaped dot device -> {other:?}"),
        }
        match repair_json(r#"{"path": "\\\\server\\share\\a.txt"}"#) {
            RepairOutcome::Valid(value) => {
                assert_eq!(value["path"], "\\\\server\\share\\a.txt");
            }
            other => panic!("already escaped server share -> {other:?}"),
        }
    }

    #[test]
    fn unquoted_forward_slash_unc_stays_one_string() {
        fn one_path(raw: &str, expected: &str) {
            match repair_json(raw) {
                RepairOutcome::Repaired { value, repairs } => {
                    assert_eq!(value["path"], expected, "{raw} {value}");
                    assert!(
                        repairs
                            .iter()
                            .any(|item| item.detail.contains("bare paths")),
                        "{raw} {repairs:?}"
                    );
                    assert!(
                        repairs
                            .iter()
                            .all(|item| !item.detail.contains("stripped comments")),
                        "{raw} {repairs:?}"
                    );
                }
                other => panic!("{raw:?} -> {other:?}"),
            }
        }

        one_path("{path: //server/share/a.txt}", "//server/share/a.txt");
        match repair_json("[//server/share/a.txt]") {
            RepairOutcome::Repaired { value, repairs } => {
                assert_eq!(value[0], "//server/share/a.txt");
                assert!(
                    repairs
                        .iter()
                        .any(|item| item.detail.contains("bare paths")),
                    "{repairs:?}"
                );
                assert!(
                    repairs
                        .iter()
                        .all(|item| !item.detail.contains("stripped comments")),
                    "{repairs:?}"
                );
            }
            other => panic!("array //server -> {other:?}"),
        }
        one_path("{path: //?/C:/notes.txt}", "//?/C:/notes.txt");
        one_path(r"{path: \\server\share}", "\\\\server\\share");

        match repair_json("{a: // note}") {
            RepairOutcome::Repaired { value, .. } => {
                assert!(!value.to_string().contains("note"), "{value}");
            }
            RepairOutcome::Unfixable(_) => {}
            other => panic!("spaced // stays a comment -> {other:?}"),
        }
        match repair_json("{a: 1 // note\n}") {
            RepairOutcome::Repaired { value, .. } => {
                assert_eq!(value["a"], 1);
                assert!(!value.to_string().contains("note"), "{value}");
            }
            other => panic!("comment beside a value -> {other:?}"),
        }
        assert!(
            matches!(repair_json("{a://note}"), RepairOutcome::Unfixable(_)),
            "a // with no later slash stays unfixable"
        );
    }

    #[test]
    fn unquoted_windows_path_keeps_braces_and_the_next_path() {
        fn one_path(raw: &str, key: &str, expected: &str) {
            match repair_json(raw) {
                RepairOutcome::Repaired { value, .. } => {
                    assert_eq!(value[key], expected, "{raw} {value}");
                }
                other => panic!("{raw:?} -> {other:?}"),
            }
        }

        one_path(
            r"{path: C:\temp\{notes}.txt}",
            "path",
            "C:\\temp\\{notes}.txt",
        );
        one_path(
            r"{path: C:\Windows\Installer\{ABCDEF}\file.txt}",
            "path",
            "C:\\Windows\\Installer\\{ABCDEF}\\file.txt",
        );
        one_path(r"{path: C:\temp\a{1}.txt}", "path", "C:\\temp\\a{1}.txt");
        one_path(
            r"{path: C:\Program Files\{GUID}\file.txt}",
            "path",
            "C:\\Program Files\\{GUID}\\file.txt",
        );
        one_path(
            r"{path: C:\Program Files\{My App}\a.txt}",
            "path",
            "C:\\Program Files\\{My App}\\a.txt",
        );
        one_path(
            r"{path: C:\temp\{file name}.txt}",
            "path",
            "C:\\temp\\{file name}.txt",
        );
        one_path(r"{path: C:\a[#].txt}", "path", "C:\\a[#].txt");
        one_path(
            r"{path: C:\temp\{{id}}.txt}",
            "path",
            "C:\\temp\\{{id}}.txt",
        );
        one_path(
            r"{path: C:\temp\{report #2}.txt}",
            "path",
            "C:\\temp\\{report #2}.txt",
        );
        one_path(
            r"{path: \\server\share\{id}\a.txt}",
            "path",
            "\\\\server\\share\\{id}\\a.txt",
        );
        one_path(
            r"{path: C:\temp\{notes}.txt, line: 4}",
            "path",
            "C:\\temp\\{notes}.txt",
        );
        match repair_json(r"{path: C:\temp\{notes}.txt, line: 4}") {
            RepairOutcome::Repaired { value, .. } => assert_eq!(value["line"], 4),
            other => panic!("sibling after a brace path -> {other:?}"),
        }
        match repair_json(r"{path: C:\temp\{notes}.txt # note}") {
            RepairOutcome::Repaired { value, .. } => {
                assert_eq!(value["path"], "C:\\temp\\{notes}.txt");
            }
            other => panic!("comment after a brace path -> {other:?}"),
        }
        match repair_json(r"{cmd: {file: C:\a.txt}}") {
            RepairOutcome::Repaired { value, .. } => {
                assert_eq!(value["cmd"]["file"], "C:\\a.txt");
            }
            other => panic!("nested object -> {other:?}"),
        }
        match repair_json(r"{items: [C:\a.txt {b: 1}]}") {
            RepairOutcome::Repaired { value, .. } => {
                assert_eq!(value["items"][0], "C:\\a.txt");
                assert_eq!(value["items"][1]["b"], 1);
            }
            other => panic!("object after a path -> {other:?}"),
        }
        match repair_json(r"{path: C:\temp\{notes}") {
            RepairOutcome::Repaired { value, .. } => {
                assert_eq!(value["path"], "C:\\temp\\{notes}");
            }
            other => panic!("truncated object keeps the brace pair -> {other:?}"),
        }
        assert!(
            matches!(
                repair_json(r"{path: C:\a.txt C:\b.txt}"),
                RepairOutcome::Unfixable(_)
            ),
            "two paths in one field stay unfixable"
        );
        match repair_json(r"{path: C:\temp\a}.txt}") {
            RepairOutcome::Unfixable(message) => {
                assert!(message.contains("trailing"), "{message}");
            }
            other => panic!("unmatched brace -> {other:?}"),
        }
        match repair_json(r#"{"path": "C:\Windows\Installer\{ABCDEF}\file.txt"}"#) {
            RepairOutcome::Repaired { value, .. } => {
                assert_eq!(value["path"], "C:\\Windows\\Installer\\{ABCDEF}\\file.txt");
            }
            other => panic!("quoted brace path -> {other:?}"),
        }

        fn two(raw: &str, first: &str, second: &str) {
            match repair_json(raw) {
                RepairOutcome::Repaired { value, .. } => {
                    assert_eq!(value.as_array().map(Vec::len), Some(2), "{raw} {value}");
                    assert_eq!(value[0], first, "{raw}");
                    assert_eq!(value[1], second, "{raw}");
                }
                other => panic!("{raw:?} -> {other:?}"),
            }
        }

        two(r"[C:\a.txt C:\b.txt]", "C:\\a.txt", "C:\\b.txt");
        two(r"[C:\a.txt  C:\b.txt]", "C:\\a.txt", "C:\\b.txt");
        two(r"[C:\a.txt, C:\b.txt]", "C:\\a.txt", "C:\\b.txt");
        two(r"[C:\a #1.txt C:\b #2.txt]", "C:\\a #1.txt", "C:\\b #2.txt");
        two(r"[C:\a.txt C://Users/b.rs]", "C:\\a.txt", "C://Users/b.rs");
        two(r#"["C:\\a.txt" C:\b.txt]"#, "C:\\a.txt", "C:\\b.txt");
        two(
            r"[C:\a.txt \\server\share\b.txt]",
            "C:\\a.txt",
            "\\\\server\\share\\b.txt",
        );
        two(
            r"[\\server\a.txt \\server\b.txt]",
            "\\\\server\\a.txt",
            "\\\\server\\b.txt",
        );
        two(
            "[http://a.com https://b.com]",
            "http://a.com",
            "https://b.com",
        );
        match repair_json(r"[C:\a.txt C:\b.txt C:\c.txt]") {
            RepairOutcome::Repaired { value, repairs } => {
                assert_eq!(value.as_array().map(Vec::len), Some(3), "{value}");
                assert_eq!(value[0], "C:\\a.txt");
                assert_eq!(value[1], "C:\\b.txt");
                assert_eq!(value[2], "C:\\c.txt");
                assert!(
                    repairs
                        .iter()
                        .any(|item| item.detail.contains("missing commas")),
                    "{repairs:?}"
                );
            }
            other => panic!("three paths -> {other:?}"),
        }
        match repair_json(r"{files: [C:\a[1].txt C:\b[2].txt]}") {
            RepairOutcome::Repaired { value, repairs } => {
                assert_eq!(value["files"][0], "C:\\a[1].txt");
                assert_eq!(value["files"][1], "C:\\b[2].txt");
                assert!(
                    repairs
                        .iter()
                        .any(|item| item.detail.contains("missing commas")),
                    "{repairs:?}"
                );
            }
            other => panic!("bracket paths -> {other:?}"),
        }
        match repair_json(r"{files: [C:\a{1}.txt C:\b{2}.txt]}") {
            RepairOutcome::Repaired { value, .. } => {
                assert_eq!(value["files"][0], "C:\\a{1}.txt");
                assert_eq!(value["files"][1], "C:\\b{2}.txt");
            }
            other => panic!("brace paths -> {other:?}"),
        }
        match repair_json(r"[C:\a.txt C:\b.txt]") {
            RepairOutcome::Repaired { repairs, .. } => {
                assert!(
                    repairs
                        .iter()
                        .any(|item| item.detail.contains("missing commas")),
                    "{repairs:?}"
                );
                assert!(
                    repairs
                        .iter()
                        .any(|item| item.detail.contains("bare paths")),
                    "{repairs:?}"
                );
            }
            other => panic!("comma note -> {other:?}"),
        }
        match repair_json(r"[C:\a.txt, C:\b.txt]") {
            RepairOutcome::Repaired { repairs, .. } => {
                assert!(
                    repairs
                        .iter()
                        .all(|item| !item.detail.contains("missing commas")),
                    "{repairs:?}"
                );
            }
            other => panic!("comma already present -> {other:?}"),
        }
    }

    #[test]
    fn unquoted_path_keeps_a_comma_or_semicolon_inside_the_filename() {
        fn one_path(raw: &str, key: &str, expected: &str) {
            match repair_json(raw) {
                RepairOutcome::Repaired { value, .. } => {
                    assert_eq!(value[key], expected, "{raw} {value}");
                }
                other => panic!("{raw:?} -> {other:?}"),
            }
        }

        one_path(r"{path: C:\temp\a,b.txt}", "path", "C:\\temp\\a,b.txt");
        one_path(r"{path: C:\temp\a,b,c.txt}", "path", "C:\\temp\\a,b,c.txt");
        one_path(
            r"{path: C:\temp\Report, final.txt}",
            "path",
            "C:\\temp\\Report, final.txt",
        );
        one_path(
            r"{path: C:\temp.old\file,name.txt}",
            "path",
            "C:\\temp.old\\file,name.txt",
        );
        one_path(r"{path: C:\temp\a;b.txt}", "path", "C:\\temp\\a;b.txt");
        match repair_json(r"{path: C:\temp\a,b.txt, line: 2}") {
            RepairOutcome::Repaired { value, .. } => {
                assert_eq!(value["path"], "C:\\temp\\a,b.txt");
                assert_eq!(value["line"], 2);
            }
            other => panic!("comma name then a key -> {other:?}"),
        }
        match repair_json(r"[C:\a.txt,hello]") {
            RepairOutcome::Repaired { value, .. } => {
                assert_eq!(value[0], "C:\\a.txt");
                assert_eq!(value[1], "hello");
            }
            other => panic!("comma after an extension -> {other:?}"),
        }
        match repair_json(r"[C:\a.txt, hello]") {
            RepairOutcome::Repaired { value, .. } => {
                assert_eq!(value[0], "C:\\a.txt");
                assert_eq!(value[1], "hello");
            }
            other => panic!("spaced comma after an extension -> {other:?}"),
        }
        match repair_json(r"[C:\a.txt, C:\b.txt]") {
            RepairOutcome::Repaired { value, .. } => {
                assert_eq!(value[0], "C:\\a.txt");
                assert_eq!(value[1], "C:\\b.txt");
            }
            other => panic!("comma between two paths -> {other:?}"),
        }
        match repair_json(r"{path: C:\a.txt};") {
            RepairOutcome::Repaired { value, .. } => assert_eq!(value["path"], "C:\\a.txt"),
            other => panic!("trailing semicolon -> {other:?}"),
        }
        match repair_json(r"[C:\a, 12]") {
            RepairOutcome::Repaired { value, .. } => {
                assert_eq!(value[0], "C:\\a");
                assert_eq!(value[1], 12);
            }
            other => panic!("comma before a number -> {other:?}"),
        }
    }

    #[test]
    fn unquoted_path_keeps_a_caret() {
        match repair_json(r"{path: C:\temp\a^b.txt}") {
            RepairOutcome::Repaired { value, .. } => {
                assert_eq!(value["path"], "C:\\temp\\a^b.txt");
            }
            other => panic!("caret in a path -> {other:?}"),
        }
        match repair_json(r"{path: C:\temp\a^b.txt, line: 2}") {
            RepairOutcome::Repaired { value, .. } => {
                assert_eq!(value["path"], "C:\\temp\\a^b.txt");
                assert_eq!(value["line"], 2);
            }
            other => panic!("caret path then a key -> {other:?}"),
        }
        let schema = json!({
            "type": "object",
            "properties": { "path": {"type": "string"} }
        });
        let repaired = repair_args(&RepairRequest::new(
            "read_file",
            r"{path: C:\temp\a^b.txt}",
            Some(&schema),
        ))
        .expect("schema");
        assert_eq!(repaired.value["path"], "C:\\temp\\a^b.txt");
        assert!(matches!(
            repair_json("{n: 1^2}"),
            RepairOutcome::Unfixable(_)
        ));
    }

    #[test]
    fn quoted_windows_path_keeps_a_caret_before_a_short_escape() {
        fn path_codes(raw: &str) -> Vec<u32> {
            match repair_json(raw) {
                RepairOutcome::Repaired { value, repairs } => {
                    assert!(
                        repairs
                            .iter()
                            .any(|item| item.detail.contains("windows path")),
                        "{raw} {repairs:?}"
                    );
                    value["path"]
                        .as_str()
                        .expect("path")
                        .chars()
                        .map(u32::from)
                        .collect()
                }
                other => panic!("{raw:?} -> {other:?}"),
            }
        }

        assert_eq!(
            path_codes(r#"{"path":"C:\dir\a^\notes.txt"}"#),
            vec![
                67, 58, 92, 100, 105, 114, 92, 97, 94, 92, 110, 111, 116, 101, 115, 46, 116, 120,
                116,
            ]
        );
        assert_eq!(
            path_codes(r#"{"path":"\\server\share\a^b\notes.txt"}"#),
            vec![
                92, 92, 115, 101, 114, 118, 101, 114, 92, 115, 104, 97, 114, 101, 92, 97, 94, 98,
                92, 110, 111, 116, 101, 115, 46, 116, 120, 116,
            ]
        );
        assert_eq!(
            path_codes(r#"{"path":"C:\dir\a^\u0065.txt"}"#),
            r"C:\dir\a^\u0065.txt"
                .chars()
                .map(u32::from)
                .collect::<Vec<_>>()
        );

        let schema = json!({
            "type": "object",
            "properties": { "path": {"type": "string"} }
        });
        let repaired = repair_args(&RepairRequest::new(
            "read_file",
            r#"{"path":"C:\dir\a^\notes.txt"}"#,
            Some(&schema),
        ))
        .expect("schema");
        let codes: Vec<u32> = repaired.value["path"]
            .as_str()
            .expect("path")
            .chars()
            .map(u32::from)
            .collect();
        assert_eq!(
            codes,
            vec![
                67, 58, 92, 100, 105, 114, 92, 97, 94, 92, 110, 111, 116, 101, 115, 46, 116, 120,
                116,
            ]
        );
    }

    #[test]
    fn quoted_root_filename_keeps_a_caret_after_a_short_escape() {
        fn path_codes(raw: &str) -> Vec<u32> {
            match repair_json(raw) {
                RepairOutcome::Valid(value) | RepairOutcome::Repaired { value, .. } => {
                    value["path"]
                        .as_str()
                        .expect("path")
                        .chars()
                        .map(u32::from)
                        .collect()
                }
                other => panic!("{raw:?} -> {other:?}"),
            }
        }

        assert_eq!(
            path_codes(r#"{"path":"C:\n^otes.txt"}"#),
            "C:\\n^otes.txt".chars().map(u32::from).collect::<Vec<_>>()
        );
        assert_eq!(
            path_codes(r#"{"path":"C:\t^emp\a.txt"}"#),
            "C:\\t^emp\\a.txt"
                .chars()
                .map(u32::from)
                .collect::<Vec<_>>()
        );
        assert_eq!(
            path_codes(r#"{"path":"C:\b^in\tool.exe"}"#),
            "C:\\b^in\\tool.exe"
                .chars()
                .map(u32::from)
                .collect::<Vec<_>>()
        );
        assert_eq!(
            path_codes(r#"{"path":"C:\r^eport.txt"}"#),
            "C:\\r^eport.txt".chars().map(u32::from).collect::<Vec<_>>()
        );
        assert_eq!(
            path_codes(r#"{"path":"C:\f^ile.txt"}"#),
            "C:\\f^ile.txt".chars().map(u32::from).collect::<Vec<_>>()
        );
        let see = match repair_json(r#"{"text":"see C:\n^otes.txt"}"#) {
            RepairOutcome::Valid(value) | RepairOutcome::Repaired { value, .. } => value["text"]
                .as_str()
                .expect("text")
                .chars()
                .map(u32::from)
                .collect::<Vec<_>>(),
            other => panic!("{other:?}"),
        };
        assert_eq!(
            see,
            "see C:\\n^otes.txt"
                .chars()
                .map(u32::from)
                .collect::<Vec<_>>()
        );
        assert_eq!(
            path_codes("{path: 'C:\\n^otes.txt'}"),
            "C:\\n^otes.txt".chars().map(u32::from).collect::<Vec<_>>()
        );
        assert_eq!(
            path_codes(r#"{"path":"C:\n{otes.txt"}"#),
            "C:\\n{otes.txt".chars().map(u32::from).collect::<Vec<_>>()
        );
        assert_eq!(
            path_codes(r#"{"path":"C:\n#2.txt"}"#),
            "C:\\n#2.txt".chars().map(u32::from).collect::<Vec<_>>()
        );
        assert_eq!(
            path_codes(r#"{"path":"C:\n[1].txt"}"#),
            "C:\\n[1].txt".chars().map(u32::from).collect::<Vec<_>>()
        );
    }

    #[test]
    fn relative_windows_path_keeps_short_escapes() {
        fn codes(raw: &str, field: &str) -> Vec<u32> {
            match repair_json(raw) {
                RepairOutcome::Valid(value) | RepairOutcome::Repaired { value, .. } => value[field]
                    .as_str()
                    .expect(field)
                    .chars()
                    .map(u32::from)
                    .collect(),
                other => panic!("{raw:?} -> {other:?}"),
            }
        }

        assert_eq!(
            codes(r#"{"path":"src\notes.txt"}"#, "path"),
            "src\\notes.txt".chars().map(u32::from).collect::<Vec<_>>()
        );
        assert_eq!(
            codes(r#"{"path":"src\bin\tool.exe"}"#, "path"),
            "src\\bin\\tool.exe"
                .chars()
                .map(u32::from)
                .collect::<Vec<_>>()
        );
        assert_eq!(
            codes(r#"{"path":".\notes.txt"}"#, "path"),
            ".\\notes.txt".chars().map(u32::from).collect::<Vec<_>>()
        );
        assert_eq!(
            codes(r#"{"path":"..\temp\a.txt"}"#, "path"),
            "..\\temp\\a.txt".chars().map(u32::from).collect::<Vec<_>>()
        );
        assert_eq!(
            codes(r#"{"path":"\notes.txt"}"#, "path"),
            "\\notes.txt".chars().map(u32::from).collect::<Vec<_>>()
        );
        assert_eq!(
            codes(r#"{path: 'src\notes.txt'}"#, "path"),
            "src\\notes.txt".chars().map(u32::from).collect::<Vec<_>>()
        );
        assert_eq!(
            codes(r#"{"text":"see src\notes.txt"}"#, "text"),
            "see src\\notes.txt"
                .chars()
                .map(u32::from)
                .collect::<Vec<_>>()
        );
        assert_eq!(
            codes(r#"{path: src\notes.txt}"#, "path"),
            "src\\notes.txt".chars().map(u32::from).collect::<Vec<_>>()
        );
    }

    #[test]
    fn path_keeps_a_character_outside_the_allowlist() {
        fn codes(raw: &str, field: &str) -> Vec<u32> {
            match repair_json(raw) {
                RepairOutcome::Valid(value) | RepairOutcome::Repaired { value, .. } => value[field]
                    .as_str()
                    .expect(field)
                    .chars()
                    .map(u32::from)
                    .collect(),
                other => panic!("{raw:?} -> {other:?}"),
            }
        }

        assert_eq!(
            codes(r#"{"path":"C:\dir\a|\notes.txt"}"#, "path"),
            "C:\\dir\\a|\\notes.txt"
                .chars()
                .map(u32::from)
                .collect::<Vec<_>>()
        );
        assert_eq!(
            codes(r#"{"text":"see C:\dir\a<\notes.txt"}"#, "text"),
            "see C:\\dir\\a<\\notes.txt"
                .chars()
                .map(u32::from)
                .collect::<Vec<_>>()
        );
        assert_eq!(
            codes(r#"{path: 'C:\dir\a`\notes.txt'}"#, "path"),
            "C:\\dir\\a`\\notes.txt"
                .chars()
                .map(u32::from)
                .collect::<Vec<_>>()
        );
        assert_eq!(
            codes(r#"{"path":"\\server\share\a|\notes.txt"}"#, "path"),
            "\\\\server\\share\\a|\\notes.txt"
                .chars()
                .map(u32::from)
                .collect::<Vec<_>>()
        );
        assert_eq!(
            codes(r#"{path: C:\dir\a|\notes.txt}"#, "path"),
            "C:\\dir\\a|\\notes.txt"
                .chars()
                .map(u32::from)
                .collect::<Vec<_>>()
        );
        for mark in [
            '>', '\u{2013}', '\u{2014}', '\u{00B7}', '\u{2026}', '\u{20AC}', '\u{00A5}', '\u{3000}',
        ] {
            let raw = format!("{{\"path\":\"C:\\dir\\a{mark}\\notes.txt\"}}");
            let expect = format!("C:\\dir\\a{mark}\\notes.txt");
            assert_eq!(
                codes(&raw, "path"),
                expect.chars().map(u32::from).collect::<Vec<_>>(),
                "{raw}"
            );
        }
    }

    #[test]
    fn unquoted_path_keeps_an_ideographic_space() {
        let raw = "{path: C:\\dir\\a\u{3000}\\notes.txt}";
        match repair_json(raw) {
            RepairOutcome::Valid(value) | RepairOutcome::Repaired { value, .. } => {
                let codes: Vec<u32> = value["path"]
                    .as_str()
                    .expect("path")
                    .chars()
                    .map(u32::from)
                    .collect();
                assert_eq!(
                    codes,
                    "C:\\dir\\a\u{3000}\\notes.txt"
                        .chars()
                        .map(u32::from)
                        .collect::<Vec<_>>()
                );
            }
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn invalid_pattern_is_not_ok() {
        let lookahead = json!({"type": "string", "pattern": "(?=a)"});
        let err = normalize(&json!("b"), &lookahead).expect_err("lookahead");
        assert!(
            err.to_string().contains("pattern was not evaluated"),
            "{err}"
        );
        let unclosed = json!({"type": "string", "pattern": "("});
        let err = normalize(&json!("b"), &unclosed).expect_err("unclosed");
        assert!(
            err.to_string().contains("pattern was not evaluated"),
            "{err}"
        );
        let typeless = json!({"pattern": "(?=a)"});
        let ok = normalize(&json!("b"), &typeless).expect("typeless pattern");
        assert_eq!(ok.value, json!("b"));
        let empty = json!({"type": "string", "pattern": ""});
        let ok = normalize(&json!("b"), &empty).expect("empty pattern");
        assert_eq!(ok.value, json!("b"));
    }

    #[test]
    fn pattern_mismatch_is_not_ok() {
        let schema = json!({"type": "string", "pattern": "^src/"});
        let result = normalize(&json!("C:\\notes.txt"), &schema);
        assert!(
            result.is_err(),
            "a pattern mismatch must not return Ok: {result:?}"
        );
        let ok = normalize(&json!("src/notes.txt"), &schema).expect("matching pattern");
        assert_eq!(ok.value, json!("src/notes.txt"));
    }

    #[test]
    fn applicator_pattern_mismatch_is_not_ok() {
        let patterns = json!({
            "oneOf": [
                {"type": "string", "pattern": "^a"},
                {"type": "string", "pattern": "^b"}
            ]
        });
        let err = normalize(&json!("zzz"), &patterns).expect_err("two patterns");
        assert!(
            err.to_string().contains("value does not match pattern"),
            "{err}"
        );
        let kept = normalize(&json!("a"), &patterns).expect("one pattern accepts");
        assert_eq!(kept.value, "a");

        let all_after_type = json!({
            "allOf": [
                {"type": "number"},
                {"type": "string", "pattern": "^a"}
            ]
        });
        let err = normalize(&json!("zzz"), &all_after_type).expect_err("allOf after type");
        assert!(
            err.to_string().contains("value does not match pattern"),
            "{err}"
        );
        let all_pattern = json!({
            "allOf": [{"type": "string", "pattern": "^a"}]
        });
        let err = normalize(&json!("zzz"), &all_pattern).expect_err("allOf pattern");
        assert!(
            err.to_string().contains("value does not match pattern"),
            "{err}"
        );
        let all_length = json!({
            "allOf": [
                {"type": "string", "pattern": "^a"},
                {"minLength": 5}
            ]
        });
        let err = normalize(&json!("ab"), &all_length).expect_err("pattern and length");
        assert!(
            err.to_string()
                .contains("coerced value is outside the schema length"),
            "{err}"
        );
        let lone_length = json!({"allOf": [{"minLength": 5}]});
        let kept = normalize(&json!("ab"), &lone_length).expect("length only");
        assert_eq!(kept.value, "ab");
        assert!(kept.rewrites.is_empty());

        let then_only = json!({
            "if": {"type": "string", "pattern": "^a"},
            "then": {"minLength": 1}
        });
        let err = normalize(&json!("zzz"), &then_only).expect_err("if then");
        assert!(
            err.to_string().contains("value does not match pattern"),
            "{err}"
        );

        let excluded = json!({
            "type": "string",
            "not": {"type": "string", "pattern": "^a"}
        });
        let err = normalize(&json!("abc"), &excluded).expect_err("not hit");
        assert!(
            err.to_string().contains("coerced value is excluded by not"),
            "{err}"
        );
        let kept = normalize(&json!("zzz"), &excluded).expect("not miss");
        assert_eq!(kept.value, "zzz");
        assert!(kept.rewrites.is_empty());
        let invalid_not = json!({
            "type": "string",
            "not": {"type": "string", "pattern": "(?=a)"}
        });
        let err = normalize(&json!("b"), &invalid_not).expect_err("invalid not");
        assert!(
            err.to_string().contains("pattern was not evaluated"),
            "{err}"
        );
        let invalid_not_after_integer = json!({
            "type": "integer",
            "not": {"type": "string", "pattern": "(?=a)"}
        });
        let err = normalize(&json!("1"), &invalid_not_after_integer)
            .expect_err("invalid not after coerce");
        assert!(
            err.to_string().contains("pattern was not evaluated"),
            "{err}"
        );

        let integer_or_pattern = json!({
            "oneOf": [
                {"type": "integer"},
                {"type": "string", "pattern": "^a"}
            ]
        });
        // "12" is Ok number 12, not Err. The integer branch is the only
        // acceptor.
        // https://github.com/argmend/argmend/issues/267#issuecomment-7822404928
        let kept = normalize(&json!("12"), &integer_or_pattern).expect("integer branch");
        assert_eq!(kept.value, 12);
        let err = normalize(&json!("zzz"), &integer_or_pattern).expect_err("integer oneOf miss");
        assert!(
            err.to_string().contains("value does not match pattern"),
            "{err}"
        );
        let any = json!({
            "anyOf": [
                {"type": "integer"},
                {"type": "string", "pattern": "^a"}
            ]
        });
        let err = normalize(&json!("zzz"), &any).expect_err("anyOf miss");
        assert!(
            err.to_string().contains("value does not match pattern"),
            "{err}"
        );

        let contained = json!({
            "contains": {"type": "string", "pattern": "^a"},
            "minContains": 1
        });
        let err = normalize(&json!(["zz"]), &contained).expect_err("contains miss");
        assert!(
            err.to_string().contains("coerced value misses contains"),
            "{err}"
        );
        let kept = normalize(&json!(["a"]), &contained).expect("contains hit");
        assert_eq!(kept.value, json!(["a"]));
        assert!(kept.rewrites.is_empty());
        let invalid_contains = json!({
            "contains": {"type": "string", "pattern": "(?=a)"},
            "minContains": 1
        });
        let err = normalize(&json!(["zz"]), &invalid_contains).expect_err("invalid contains");
        assert!(
            err.to_string().contains("pattern was not evaluated"),
            "{err}"
        );

        let else_length = json!({
            "if": {"type": "string", "pattern": "^a"},
            "else": {"minLength": 1}
        });
        let kept = normalize(&json!("zzz"), &else_length).expect("else length");
        assert_eq!(kept.value, "zzz");
        assert!(kept.rewrites.is_empty());
        let else_integer = json!({
            "if": {"type": "string", "pattern": "^a"},
            "else": {"type": "integer"}
        });
        let kept = normalize(&json!("9"), &else_integer).expect("else integer");
        assert_eq!(kept.value, 9);
        let else_bound = json!({
            "type": "integer",
            "if": {"type": "string", "pattern": "^a"},
            "else": {"maximum": 100}
        });
        let kept = normalize(&json!("9"), &else_bound).expect("else bound");
        assert_eq!(kept.value, 9);
        let bare_if = json!({
            "type": "integer",
            "if": {"type": "string", "pattern": "^a"}
        });
        let kept = normalize(&json!("9"), &bare_if).expect("no then");
        assert_eq!(kept.value, 9);
        let err = normalize(&json!("zzz"), &bare_if).expect_err("no then miss");
        assert!(
            err.to_string().contains("value does not match pattern"),
            "{err}"
        );
        let then_integer = json!({
            "type": "integer",
            "if": {"type": "string", "pattern": "^a"},
            "then": {"minLength": 1}
        });
        let kept = normalize(&json!("9"), &then_integer).expect("then after coerce");
        assert_eq!(kept.value, 9);
        let err = normalize(&json!("zzz"), &then_integer).expect_err("then still a string");
        assert!(
            err.to_string().contains("value does not match pattern"),
            "{err}"
        );
        let invalid_if = json!({
            "if": {"type": "string", "pattern": "(?=a)"},
            "else": {"type": "integer"}
        });
        let err = normalize(&json!("b"), &invalid_if).expect_err("invalid if");
        assert!(
            err.to_string().contains("pattern was not evaluated"),
            "{err}"
        );

        let direct = json!({"type": "string", "pattern": "^src/"});
        let err = normalize(&json!("C:\\notes.txt"), &direct).expect_err("direct miss");
        assert!(
            err.to_string().contains("value does not match pattern"),
            "{err}"
        );
        let kept = normalize(&json!("src/a.txt"), &direct).expect("direct hit");
        assert_eq!(kept.value, "src/a.txt");
        let formatted = json!({"type": "string", "format": "date"});
        let err = normalize(&json!("b"), &formatted).expect_err("format");
        assert!(
            err.to_string().contains("format was not evaluated"),
            "{err}"
        );

        let prefix = json!({
            "prefixItems": [{"type": "string", "pattern": "^a"}]
        });
        let err = normalize(&json!(["zzz"]), &prefix).expect_err("prefixItems");
        assert!(
            err.to_string().contains("value does not match pattern"),
            "{err}"
        );
    }

    #[test]
    fn local_ref_ignores_defs_and_annotations() {
        let rooted = json!({
            "$defs": {"num": {"type": "integer"}},
            "$ref": "#/$defs/num"
        });
        let repaired = normalize(&json!("1"), &rooted).expect("defs beside ref");
        assert_eq!(repaired.value, json!(1));

        let commented = json!({
            "type": "object",
            "properties": {"n": {"$ref": "#/$defs/num", "$comment": "n"}},
            "$defs": {"num": {"type": "integer"}}
        });
        let repaired = normalize(&json!({"n": "1"}), &commented).expect("comment beside ref");
        assert_eq!(repaired.value["n"], json!(1));

        let drafted = json!({
            "$schema": "https://json-schema.org/draft/2020-12/schema",
            "$ref": "#/$defs/num",
            "$defs": {"num": {"type": "integer"}}
        });
        let repaired = normalize(&json!("1"), &drafted).expect("schema beside ref");
        assert_eq!(repaired.value, json!(1));

        let missing = json!({
            "$ref": "#/$defs/num",
            "$defs": {}
        });
        let repaired = normalize(&json!("1"), &missing).expect("missing target");
        assert_eq!(repaired.value, json!("1"));
    }

    #[test]
    fn a_sibling_maximum_applies_after_a_local_ref() {
        let schema = json!({
            "$ref": "#/$defs/num",
            "maximum": 10,
            "$defs": {"num": {"type": "integer"}}
        });
        let repaired = normalize(&json!("1"), &schema).expect("inside");
        assert_eq!(repaired.value, 1);
        let err = normalize(&json!("11"), &schema).expect_err("outside");
        assert!(err.to_string().contains("bounds"), "{err}");
    }

    #[test]
    fn a_dynamic_ref_uses_the_local_target() {
        let schema = json!({
            "$dynamicRef": "#/$defs/num",
            "$defs": {"num": {"type": "integer"}}
        });
        let repaired = normalize(&json!("1"), &schema).expect("dynamic");
        assert_eq!(repaired.value, 1);
        let remote = json!({"$ref": "https://example.com/num.json"});
        let err = normalize(&json!("1"), &remote).expect_err("remote");
        assert_eq!(err.to_string(), "remote ref was not evaluated");
        assert!(!err.to_string().contains("example.com"));
        let missing = json!({"$dynamicRef": "#/$defs/missing", "$defs": {}});
        let repaired = normalize(&json!("1"), &missing).expect("missing");
        assert_eq!(repaired.value, "1");
    }

    #[test]
    fn local_ref_applies_the_target_schema() {
        let schema = json!({
            "type": "object",
            "properties": {"n": {"$ref": "#/$defs/num"}},
            "$defs": {"num": {"type": "integer"}}
        });
        let repaired = normalize(&json!({"n": "1"}), &schema).expect("local ref");
        assert_eq!(repaired.value["n"], json!(1));
    }

    #[test]
    fn nesting_limit_defaults_to_128_and_can_be_raised() {
        let mut deep = json!(1);
        for _ in 0..129 {
            deep = json!([deep]);
        }
        let schema = json!({"type": "array"});
        let err = normalize(&deep, &schema).expect_err("default cap");
        assert!(err.to_string().contains("nested too deeply"), "{err}");

        let mut options = RepairOptions::new();
        options.max_depth = 200;
        normalize_with(&deep, &schema, options).expect("raised cap");
    }

    #[test]
    fn boolean_false_schema_rejects() {
        let err = normalize(&json!("nope"), &json!(false)).expect_err("false schema");
        assert!(err.to_string().contains("false"), "{err}");
        let ok = normalize(&json!("nope"), &json!(true)).expect("true schema");
        assert_eq!(ok.value, json!("nope"));
        assert!(ok.rewrites.is_empty());
    }

    #[test]
    fn caret_between_numbers_stays_unfixable() {
        let outcome = repair_json("{n: 1^2}");
        assert!(
            matches!(outcome, RepairOutcome::Unfixable(_)),
            "{outcome:?}"
        );
        match repair_json(r#"{"path":"C:\dir\a^\notes.txt"}"#) {
            RepairOutcome::Repaired { value, .. } | RepairOutcome::Valid(value) => {
                assert_eq!(value["path"], "C:\\dir\\a^\\notes.txt");
            }
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn two_json_values_stay_unfixable() {
        let outcome = repair_json(r#"{"a":1}{"b":2}"#);
        assert!(
            matches!(outcome, RepairOutcome::Unfixable(_)),
            "{outcome:?}"
        );
        let mut options = RepairOptions::new();
        options.leading_prose = true;
        let with_option = repair_json_with(r#"{"a":1}{"b":2}"#, options);
        assert!(
            matches!(
                with_option,
                RepairOutcome::Unfixable(_) | RepairOutcome::Ambiguous(_)
            ),
            "{with_option:?}"
        );
    }

    #[test]
    fn default_repair_leaves_three_options_off() {
        let prose = repair_json("Here is the call: {\"a\": 1}");
        assert!(matches!(prose, RepairOutcome::Unfixable(_)), "{prose:?}");

        let mut options = RepairOptions::new();
        options.leading_prose = true;
        match repair_json_with("Here is the call: {\"a\": 1}", options) {
            RepairOutcome::Repaired { value, .. } => assert_eq!(value["a"], 1),
            other => panic!("{other:?}"),
        }

        let schema = json!({"type": "object", "properties": {"a": {"type": "object"}}});
        let embedded = normalize(&json!({"a": "{\"b\": 1}"}), &schema).expect("default");
        assert_eq!(embedded.value["a"], json!("{\"b\": 1}"));

        let array_schema = json!({"type": "array"});
        let wrapped = normalize(&json!("x"), &array_schema).expect("default wrap");
        assert_eq!(wrapped.value, json!("x"));
    }

    #[test]
    fn preview_keeps_a_windows_separator_in_a_complete_value() {
        let preview = preview_args(r#"{"path":"src\notes.txt"}"#);
        assert!(preview.complete);
        let path = preview.value.expect("value")["path"]
            .as_str()
            .expect("path")
            .to_string();
        assert_eq!(path, "src\\notes.txt");

        let open = preview_args(r#"{"path":"C:\dir\a^\notes"#);
        assert!(open.value.is_none());
        assert!(!open.complete);

        let command = preview_args(r#"{"command":"dir C:\Windows\System32\cmd.exe"}"#);
        assert!(command.complete, "{command:?}");
        assert_eq!(
            command.value.expect("command")["command"],
            "dir C:\\Windows\\System32\\cmd.exe"
        );
    }

    #[test]
    fn path_property_keeps_a_separator_and_a_prompt_keeps_the_escape() {
        let schema = json!({
            "type": "object",
            "properties": {
                "path": {"type": "string"},
                "prompt": {"type": "string"}
            }
        });
        let repaired = repair_args(&RepairRequest::new(
            "read_file",
            r#"{"path":"C:\nWhat.txt","prompt":"Q:\nWhat"}"#,
            Some(&schema),
        ))
        .expect("schema");
        assert_eq!(repaired.value["path"], "C:\\nWhat.txt");
        assert_eq!(repaired.value["prompt"], "Q:\nWhat");
    }

    #[test]
    fn path_property_normalize_keeps_unc_and_relative_separators() {
        let schema = json!({
            "type": "object",
            "properties": {
                "path": {"type": "string"},
                "file": {"type": "string"},
                "prompt": {"type": "string"}
            }
        });
        let unc: serde_json::Value =
            serde_json::from_str(r#"{"path":"\\\\server\nshare","prompt":"Q:\nWhat"}"#)
                .expect("unc json");
        let repaired = normalize(&unc, &schema).expect("unc");
        assert_eq!(repaired.value["path"], "\\\\server\\nshare");
        assert_eq!(repaired.value["prompt"], "Q:\nWhat");

        let relative: serde_json::Value =
            serde_json::from_str(r#"{"path":"src\nnotes.txt"}"#).expect("relative json");
        let repaired = normalize(&relative, &schema).expect("relative");
        assert_eq!(repaired.value["path"], "src\\nnotes.txt");

        let dot: serde_json::Value =
            serde_json::from_str(r#"{"path":".\nnotes.txt"}"#).expect("dot json");
        assert_eq!(
            normalize(&dot, &schema).expect("dot").value["path"],
            ".\\nnotes.txt"
        );

        let tab: serde_json::Value =
            serde_json::from_str(r#"{"file":"src\tfile.txt"}"#).expect("tab json");
        assert_eq!(
            normalize(&tab, &schema).expect("tab").value["file"],
            "src\\tfile.txt"
        );

        let prose: serde_json::Value =
            serde_json::from_str(r#"{"path":"hello\nworld"}"#).expect("prose json");
        assert_eq!(
            normalize(&prose, &schema).expect("prose").value["path"],
            "hello\nworld"
        );
    }

    #[test]
    fn unquoted_brace_in_a_path_does_not_take_the_object_closer() {
        match repair_json("{path: C:\\dir\\a{file.txt\u{7d}") {
            RepairOutcome::Repaired { value, .. } | RepairOutcome::Valid(value) => {
                assert_eq!(value["path"], "C:\\dir\\a{file.txt");
            }
            other => panic!("{other:?}"),
        }
        match repair_json(r"{path: C:\dir\a{notes}.txt}") {
            RepairOutcome::Repaired { value, .. } | RepairOutcome::Valid(value) => {
                assert_eq!(value["path"], "C:\\dir\\a{notes}.txt");
            }
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn a_number_at_eof_stays_unfixable() {
        let cut = repair_json("{a: 12");
        assert!(matches!(cut, RepairOutcome::Unfixable(_)), "{cut:?}");
        match repair_json("{a: 12 ") {
            RepairOutcome::Repaired { value, .. } | RepairOutcome::Valid(value) => {
                assert_eq!(value["a"], 12);
            }
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn many_commas_in_a_filename_stay_one_path() {
        let body = "a,".repeat(2_000);
        let raw = format!(r"{{path: C:\temp\{body}z.txt}}");
        let started = std::time::Instant::now();
        match repair_json(&raw) {
            RepairOutcome::Repaired { value, .. } => {
                let path = value["path"].as_str().expect("path");
                assert!(path.ends_with("z.txt"), "{path}");
                assert!(path.contains("a,a,a"), "{path}");
            }
            other => panic!("{other:?}"),
        }
        let elapsed = started.elapsed();
        assert!(elapsed.as_millis() < 500, "comma path took {elapsed:?}");
    }

    #[test]
    fn many_ideographic_spaces_stay_fast() {
        let spaces = "\u{3000}".repeat(8_000);
        let raw = format!("{{a: 1{spaces}b: 2}}");
        let started = std::time::Instant::now();
        let outcome = repair_json(&raw);
        let elapsed = started.elapsed();
        match outcome {
            RepairOutcome::Repaired { value, .. } | RepairOutcome::Valid(value) => {
                assert_eq!(value["a"], 1);
                assert_eq!(value["b"], 2);
            }
            other => panic!("{other:?}"),
        }
        assert!(
            elapsed.as_millis() < 500,
            "ideographic spaces took {elapsed:?}"
        );
    }

    #[test]
    fn comment_after_a_port_or_path_digit_stays_in_the_value() {
        match repair_json("{url: http://example.com:8080//api, n: 1}") {
            RepairOutcome::Repaired { value, .. } => {
                assert_eq!(value["url"], "http://example.com:8080//api");
                assert_eq!(value["n"], 1);
            }
            other => panic!("port then two slashes -> {other:?}"),
        }
        match repair_json("{url: http://example.com:8080/api, n: 1}") {
            RepairOutcome::Repaired { value, .. } => {
                assert_eq!(value["url"], "http://example.com:8080/api");
                assert_eq!(value["n"], 1);
            }
            other => panic!("single slash after a port -> {other:?}"),
        }
        match repair_json(r"{p: C:\2/*x*/y.txt}") {
            RepairOutcome::Repaired { value, .. } => {
                assert_eq!(value["p"], "C:\\2/*x*/y.txt");
            }
            other => panic!("block mark in a path -> {other:?}"),
        }
        match repair_json("{n: 12 // keep\n, m: 3}") {
            RepairOutcome::Repaired { value, .. } => {
                assert_eq!(value["n"], 12);
                assert_eq!(value["m"], 3);
                assert_eq!(value.as_object().expect("object").len(), 2);
            }
            other => panic!("comment after a number -> {other:?}"),
        }
    }

    #[test]
    fn number_spellings_inside_a_path_stay_text() {
        match repair_json(r"{p: C:\dir\0x10\a.txt}") {
            RepairOutcome::Repaired { value, .. } => {
                assert_eq!(value["p"], "C:\\dir\\0x10\\a.txt");
            }
            other => panic!("hex path -> {other:?}"),
        }
        match repair_json("{u: http://example.com/a/0b1010, n: 1}") {
            RepairOutcome::Repaired { value, .. } => {
                assert_eq!(value["u"], "http://example.com/a/0b1010");
                assert_eq!(value["n"], 1);
            }
            other => panic!("binary url -> {other:?}"),
        }
        match repair_json(r"{p: C:\dir\0o10\a.txt}") {
            RepairOutcome::Repaired { value, .. } => {
                assert_eq!(value["p"], "C:\\dir\\0o10\\a.txt");
            }
            other => panic!("octal path -> {other:?}"),
        }
        match repair_json(r"{p: C:\1_2}") {
            RepairOutcome::Repaired { value, .. } => assert_eq!(value["p"], "C:\\1_2"),
            other => panic!("underscore path -> {other:?}"),
        }
        match repair_json("{u: http://example.com/1.}") {
            RepairOutcome::Repaired { value, .. } => {
                assert_eq!(value["u"], "http://example.com/1.");
            }
            other => panic!("trailing dot in a url -> {other:?}"),
        }
        match repair_json("{n: 0x10, m: 1_000, k: 1.}") {
            RepairOutcome::Repaired { value, .. } => {
                assert_eq!(value["n"], 16);
                assert_eq!(value["m"], 1000);
                assert_eq!(value["k"], 1.0);
            }
            other => panic!("bare numbers still rewrite -> {other:?}"),
        }
        match repair_json(r#"{a: """price is "0x10" today"""}"#) {
            RepairOutcome::Repaired { value, .. } => {
                assert_eq!(value["a"], "price is \"0x10\" today");
            }
            other => panic!("triple quote hex -> {other:?}"),
        }
        match repair_json(r#"{a: """keep 0x10"""}"#) {
            RepairOutcome::Repaired { value, .. } => assert_eq!(value["a"], "keep 0x10"),
            other => panic!("triple quote without an inner quote -> {other:?}"),
        }
    }

    #[test]
    fn comment_marks_inside_triple_quotes_stay() {
        match repair_json(r#"{a: """say "hello // world" today"""}"#) {
            RepairOutcome::Repaired { value, .. } => {
                assert_eq!(value["a"], "say \"hello // world\" today");
            }
            other => panic!("line mark inside triple quotes -> {other:?}"),
        }
        match repair_json(r#"{a: """call("/*keep*/")"""}"#) {
            RepairOutcome::Repaired { value, .. } => {
                assert_eq!(value["a"], "call(\"/*keep*/\")");
            }
            other => panic!("block mark inside triple quotes -> {other:?}"),
        }
        match repair_json(r#"{a: """note "see # tag" today"""}"#) {
            RepairOutcome::Repaired { value, .. } => {
                assert_eq!(value["a"], "note \"see # tag\" today");
            }
            other => panic!("hash inside triple quotes -> {other:?}"),
        }
        match repair_json(r#"{n: 1 // """no""", m: 2}"#) {
            RepairOutcome::Repaired { value, .. } => {
                assert_eq!(value["n"], 1);
                assert!(value.get("m").is_none(), "{value}");
                assert_eq!(value.as_object().expect("object").len(), 1);
            }
            other => panic!("triple quote inside a line comment -> {other:?}"),
        }
        match repair_json("{n: 12 // keep, m: 3}") {
            RepairOutcome::Repaired { value, .. } => {
                assert_eq!(value["n"], 12);
                assert!(value.get("m").is_none(), "{value}");
                assert_eq!(value.as_object().expect("object").len(), 1);
            }
            other => panic!("same-line comment drops the next field -> {other:?}"),
        }
        match repair_json("{n: 12 // keep}") {
            RepairOutcome::Repaired { value, .. } => {
                assert_eq!(value["n"], 12);
                assert!(!value.to_string().contains("keep"), "{value}");
            }
            other => panic!("line comment still drops -> {other:?}"),
        }
        match repair_json("{u: http://example.com/a, n: 1}") {
            RepairOutcome::Repaired { value, .. } => {
                assert_eq!(value["u"], "http://example.com/a");
                assert_eq!(value["n"], 1);
            }
            other => panic!("url outside a string -> {other:?}"),
        }
    }

    #[test]
    fn comment_marks_inside_single_triple_quotes_stay() {
        match repair_json("{a: '''hello'''}") {
            RepairOutcome::Repaired { value, .. } => {
                assert_eq!(value["a"], "hello");
            }
            other => panic!("single triple quotes -> {other:?}"),
        }
        match repair_json(r#"{a: '''say "hello // world" today'''}"#) {
            RepairOutcome::Repaired { value, .. } => {
                let text = value["a"].as_str().expect("string");
                assert_eq!(text, "say \"hello // world\" today");
                assert!(!text.contains('\\'), "{text}");
            }
            other => panic!("line mark inside single triple quotes -> {other:?}"),
        }
        match repair_json(r#"{a: '''say "hello // world" today''', b: 2}"#) {
            RepairOutcome::Repaired { value, .. } => {
                assert_eq!(value["a"], "say \"hello // world\" today");
                assert_eq!(value["b"], 2);
            }
            other => panic!("single triple quotes then a number -> {other:?}"),
        }
        match repair_json(r"{a: '''say 'hello // world' today'''}") {
            RepairOutcome::Repaired { value, .. } => {
                assert_eq!(value["a"], "say 'hello // world' today");
            }
            other => panic!("slashes inside single triple quotes -> {other:?}"),
        }
        match repair_json("{n: 1 // '''no''', m: 2}") {
            RepairOutcome::Repaired { value, .. } => {
                assert_eq!(value["n"], 1);
                assert!(value.get("m").is_none(), "{value}");
                assert_eq!(value.as_object().expect("object").len(), 1);
            }
            other => panic!("single triple quote inside a line comment -> {other:?}"),
        }
    }

    #[test]
    fn a_hostname_or_filename_after_json_is_not_prose() {
        assert!(matches!(
            repair_json(r#"{"a":1} www.example.com"#),
            RepairOutcome::Unfixable(_)
        ));
        match repair_json("{\"a\": 1}\nThanks") {
            RepairOutcome::Repaired { value, .. } => assert_eq!(value["a"], 1),
            other => panic!("Thanks is still prose -> {other:?}"),
        }
        match repair_json("{\"a\": 1} ... done") {
            RepairOutcome::Repaired { value, .. } => assert_eq!(value["a"], 1),
            other => panic!("ellipsis is still prose -> {other:?}"),
        }
    }

    #[test]
    fn a_relative_path_or_quoted_string_after_json_is_not_prose() {
        for raw in ["{\"a\":1} 'hello'", "```json\n{\"a\": 1}\n```\n'hello'"] {
            let outcome = repair_json(raw);
            assert!(
                matches!(outcome, RepairOutcome::Unfixable(_)),
                "{raw:?} -> {outcome:?}"
            );
        }
        // The name is historical for this one repair. The fence note is the
        // only rewrite: unwrap_fence returns before the prose note.
        match repair_json("```json\n{\"a\": 1}\n```\n./notes.txt") {
            RepairOutcome::Repaired { value, repairs } => {
                assert_eq!(value, json!({"a": 1}));
                assert!(
                    repairs.iter().any(|item| {
                        item.kind == RewriteKind::Fence && item.detail == "unwrapped markdown fence"
                    }),
                    "{repairs:?}"
                );
                assert!(
                    repairs
                        .iter()
                        .all(|item| item.detail != "removed trailing prose"),
                    "{repairs:?}"
                );
            }
            other => panic!("fenced path -> {other:?}"),
        }
    }

    #[test]
    fn a_trailing_copy_of_a_string_value_is_prose() {
        // #312: other.rs is the same one-dot filename as file.txt, so it is
        // removed even though #298 listed that shape as unfixable.
        for raw in [r#"{"path":"a.rs"} a.rs"#, r#"{"path":"a.rs"} other.rs"#] {
            match repair_json(raw) {
                RepairOutcome::Repaired { value, repairs } => {
                    assert_eq!(value["path"], "a.rs", "{raw} -> {value}");
                    assert!(
                        repairs
                            .iter()
                            .any(|item| item.detail == "removed trailing prose"),
                        "{raw} {repairs:?}"
                    );
                }
                other => panic!("{raw} -> {other:?}"),
            }
        }
    }

    #[test]
    fn a_trailing_path_after_one_object_is_prose() {
        for raw in [
            r#"{"a":1} file.txt"#,
            r#"{"a":1} ./notes.txt"#,
            r#"{"path":"a.rs"} ./a.rs"#,
            r#"{"a":1} ../temp\a.txt"#,
            r#"{"a":1} .\notes.txt"#,
            r#"{"a":1} \notes.txt"#,
            r#"{"a":1} \\server\share"#,
            r#"{"path":"a.rs"} C:\src\a.rs"#,
            r#"{"a":1} \nnotes.txt"#,
        ] {
            match repair_json(raw) {
                RepairOutcome::Repaired { value, repairs } => {
                    assert!(
                        repairs
                            .iter()
                            .any(|item| item.detail == "removed trailing prose"),
                        "{raw} {repairs:?}"
                    );
                    assert!(
                        value.get("b").is_none(),
                        "{raw} kept a second value {value}"
                    );
                }
                other => panic!("{raw} -> {other:?}"),
            }
        }
        match repair_json(r#"{"a":1} ./notes.txt"#) {
            RepairOutcome::Repaired { value, .. } => assert_eq!(value["a"], 1),
            other => panic!("{other:?}"),
        }
        match repair_json(r#"{"path":"a.rs"} C:\src\a.rs"#) {
            RepairOutcome::Repaired { value, .. } => assert_eq!(value["path"], "a.rs"),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn a_trailing_label_after_one_object_is_prose() {
        for raw in [r#"{"a":1} See: note"#, r#"{"a":1} "b": later"#] {
            match repair_json(raw) {
                RepairOutcome::Repaired { value, repairs } => {
                    assert_eq!(value["a"], 1, "{raw} -> {value}");
                    assert!(
                        repairs
                            .iter()
                            .any(|item| item.detail == "removed trailing prose"),
                        "{raw} {repairs:?}"
                    );
                }
                other => panic!("{raw} -> {other:?}"),
            }
        }
        for raw in [
            r#"{"a":1} "hello""#,
            r#"{"a":1} "a:b""#,
            r#"{"a":1} {"b":2}"#,
        ] {
            let outcome = repair_json(raw);
            assert!(
                matches!(outcome, RepairOutcome::Unfixable(_)),
                "{raw:?} -> {outcome:?}"
            );
        }
        match repair_json("{a: 1 b: 2}") {
            RepairOutcome::Repaired { value, .. } => {
                assert_eq!(value["a"], 1);
                assert_eq!(value["b"], 2);
            }
            other => panic!("open object commas -> {other:?}"),
        }
    }

    #[test]
    fn a_sentence_after_a_one_element_string_array_is_prose() {
        match repair_json(r#"["a.rs"] then edit"#) {
            RepairOutcome::Repaired { value, repairs } => {
                assert_eq!(value, json!(["a.rs"]));
                assert!(
                    repairs
                        .iter()
                        .any(|item| item.detail == "removed trailing prose"),
                    "{repairs:?}"
                );
            }
            other => panic!("dotted array tail -> {other:?}"),
        }
        for raw in ["[TODO] fix it", r#"["TODO"] fix it"#, r#"["a.rs"] {"b":2}"#] {
            let outcome = repair_json(raw);
            assert!(
                matches!(outcome, RepairOutcome::Unfixable(_)),
                "{raw:?} -> {outcome:?}"
            );
        }
    }

    #[test]
    fn leading_prose_does_not_drop_a_second_literal() {
        let mut options = RepairOptions::new();
        options.leading_prose = true;
        for raw in [
            "<tool_call>{\"a\":1}</tool_call> \"b\"",
            "<tool_call>{\"a\":1}</tool_call> 2",
            "<tool_call>{\"a\":1}</tool_call> true",
            "\"b\" <tool_call>{\"a\":1}</tool_call>",
            "2 <tool_call>{\"a\":1}</tool_call>",
        ] {
            let outcome = repair_json_with(raw, options);
            assert!(
                matches!(
                    outcome,
                    RepairOutcome::Unfixable(_) | RepairOutcome::Ambiguous(_)
                ),
                "{raw:?} -> {outcome:?}"
            );
        }
        match repair_json_with("<tool_call>{\"a\":1}</tool_call>", options) {
            RepairOutcome::Repaired { value, .. } => assert_eq!(value["a"], 1),
            other => panic!("tool call alone -> {other:?}"),
        }
        match repair_json_with("<tool_call>{\"a\":1}</tool_call>\nDone.", options) {
            RepairOutcome::Repaired { value, .. } => assert_eq!(value["a"], 1),
            other => panic!("Done. after a tool call -> {other:?}"),
        }
    }

    #[test]
    fn preview_does_not_pick_a_disagreeing_duplicate_key() {
        let preview = preview_args(r#"{"a":1,"a":2}"#);
        assert!(!preview.complete);
        assert!(preview.value.is_none());
        assert!(matches!(
            repair_json(r#"{"a":1,"a":2}"#),
            RepairOutcome::Ambiguous(_)
        ));
        for raw in [
            "{\"a\":1,\"a\":2 }",
            "{\"a\":1,\"a\":2",
            "{\"a\":1,\"a\":2} thanks",
        ] {
            let open = preview_args(raw);
            assert!(open.value.is_none(), "{raw:?} -> {open:?}");
            assert!(!open.complete, "{raw:?} -> {open:?}");
        }
        let same = preview_args(r#"{"a":1,"a":1}"#);
        assert!(same.complete, "{same:?}");
        assert_eq!(same.value, Some(json!({"a": 1})));
        let open_same = preview_args("{\"a\":1,\"a\":1");
        assert!(!open_same.complete, "{open_same:?}");
        assert_eq!(open_same.value, Some(json!({"a": 1})));
        let nested = preview_args("{\"a\":{\"b\":1,\"b\":2}");
        assert!(nested.value.is_none(), "{nested:?}");
        assert!(!nested.complete, "{nested:?}");
    }

    #[test]
    fn xml_code_parameter_keeps_the_first_line_indent() {
        let raw = "<parameter name=\"code\">\n    x = 1\n    y = 2\n</parameter>";
        match repair_json(raw) {
            RepairOutcome::Repaired { value, .. } => {
                assert_eq!(value["code"], "    x = 1\n    y = 2");
            }
            other => panic!("indented code -> {other:?}"),
        }
        match repair_json("<parameter name=\"file\"> src </parameter>") {
            RepairOutcome::Repaired { value, .. } => assert_eq!(value["file"], "src"),
            other => panic!("single line still trims -> {other:?}"),
        }
    }

    #[test]
    fn many_hashes_inside_a_path_stay_in_the_name() {
        let marks = "#2".repeat(4_000);
        let raw = format!(r"{{path: C:\temp\file{marks}.txt}}");
        let started = std::time::Instant::now();
        match repair_json(&raw) {
            RepairOutcome::Repaired { value, .. } => {
                let path = value["path"].as_str().expect("path");
                assert!(path.contains("#2#2"), "{path}");
                assert!(path.ends_with(".txt"), "{path}");
            }
            other => panic!("{other:?}"),
        }
        let elapsed = started.elapsed();
        assert!(elapsed.as_millis() < 500, "hash path took {elapsed:?}");
        match repair_json(r"{path: C:\report #2.txt}") {
            RepairOutcome::Repaired { value, .. } => {
                assert_eq!(value["path"], "C:\\report #2.txt");
            }
            other => panic!("hash after a space -> {other:?}"),
        }
    }

    #[test]
    fn leading_zero_integer_string_is_not_coerced() {
        let schema = json!({"type": "object", "properties": {"n": {"type": "integer"}}});
        let repaired = normalize(&json!({"n": "01"}), &schema).expect("keep");
        assert_eq!(repaired.value["n"], "01");
        assert!(repaired.rewrites.is_empty());
        let repaired = normalize(&json!({"n": "+2"}), &schema).expect("plus");
        assert_eq!(repaired.value["n"], 2);
    }

    #[test]
    fn second_sign_is_not_a_number_token() {
        let integer = json!({"type": "integer"});
        let number = json!({"type": "number"});
        for raw in ["+-5", "+-2.0"] {
            let value = serde_json::Value::String(raw.to_string());
            let repaired = normalize(&value, &integer).expect(raw);
            assert_eq!(repaired.value, value, "{raw}");
            assert!(
                repaired.rewrites.is_empty(),
                "{raw} {:?}",
                repaired.rewrites
            );
        }
        for raw in ["+-1.5", "+-1e2"] {
            let value = serde_json::Value::String(raw.to_string());
            let repaired = normalize(&value, &number).expect(raw);
            assert_eq!(repaired.value, value, "{raw}");
            assert!(
                repaired.rewrites.is_empty(),
                "{raw} {:?}",
                repaired.rewrites
            );
        }
        let value = serde_json::Value::String("+-2".to_string());
        let repaired = normalize(&value, &json!({"enum": [-2, 5]})).expect("enum");
        assert_eq!(repaired.value, value);
        assert!(repaired.rewrites.is_empty(), "{:?}", repaired.rewrites);
        let repaired = normalize(&value, &json!({"const": -2})).expect("const");
        assert_eq!(repaired.value, value);
        assert!(repaired.rewrites.is_empty(), "{:?}", repaired.rewrites);

        let repaired = normalize(&json!("+5"), &integer).expect("+5");
        assert_eq!(repaired.value, 5);
        assert!(
            repaired
                .rewrites
                .iter()
                .any(|item| item.detail == "integer string +5"),
            "{:?}",
            repaired.rewrites
        );
        let repaired = normalize(&json!("-5"), &integer).expect("-5");
        assert_eq!(repaired.value, -5);
        assert!(
            repaired
                .rewrites
                .iter()
                .any(|item| item.detail == "integer string -5")
        );
        let repaired = normalize(&json!("+2.0"), &integer).expect("+2.0");
        assert_eq!(repaired.value, 2);
        assert!(
            repaired
                .rewrites
                .iter()
                .any(|item| item.detail == "integer string +2.0")
        );
        let repaired = normalize(&json!("-2.0"), &integer).expect("-2.0");
        assert_eq!(repaired.value, -2);
        let repaired = normalize(&json!("+1.5"), &number).expect("+1.5");
        assert_eq!(repaired.value.as_f64(), Some(1.5));
        assert!(
            repaired
                .rewrites
                .iter()
                .any(|item| item.detail == "number string +1.5")
        );
        let repaired = normalize(&json!("+1e2"), &number).expect("+1e2");
        assert_eq!(repaired.value.as_f64(), Some(100.0));
        assert!(
            repaired
                .rewrites
                .iter()
                .any(|item| item.detail == "number string +1e2")
        );
        for raw in ["++5", "-+5", "--5"] {
            let value = serde_json::Value::String(raw.to_string());
            let repaired = normalize(&value, &integer).expect(raw);
            assert_eq!(repaired.value, value, "{raw}");
            assert!(repaired.rewrites.is_empty(), "{raw}");
        }
        match repair_json(r#"{"a": +-5}"#) {
            RepairOutcome::Unfixable(reason) => {
                assert!(
                    reason.contains("parse failed after all repairs"),
                    "{reason}"
                );
            }
            other => panic!("bare +-5 {other:?}"),
        }
    }

    #[test]
    fn integer_string_above_i64_max_coerces_when_it_fits_u64() {
        let integer = json!({"type": "integer"});
        let number = json!({"type": "number"});

        let repaired = normalize(&json!("9223372036854775808"), &integer).expect("above i64");
        assert_eq!(repaired.value.as_u64(), Some(9223372036854775808));
        assert!(repaired.value.as_i64().is_none());
        assert!(
            repaired
                .rewrites
                .iter()
                .any(|item| item.detail == "integer string 9223372036854775808"),
            "{:?}",
            repaired.rewrites
        );

        let repaired = normalize(&json!("18446744073709551615"), &integer).expect("u64 max");
        assert_eq!(repaired.value.as_u64(), Some(18446744073709551615));
        assert!(repaired.value.as_i64().is_none());

        let kept = json!("18446744073709551616");
        let repaired = normalize(&kept, &integer).expect("past u64");
        assert_eq!(repaired.value, kept);
        assert!(repaired.rewrites.is_empty());

        let repaired = normalize(&json!("+9223372036854775808"), &integer).expect("unary plus");
        assert_eq!(repaired.value.as_u64(), Some(9223372036854775808));
        assert!(
            repaired
                .rewrites
                .iter()
                .any(|item| item.detail == "integer string +9223372036854775808"),
            "{:?}",
            repaired.rewrites
        );

        let repaired = normalize(&json!("9223372036854775808.0"), &integer).expect("zero fraction");
        assert_eq!(repaired.value.as_u64(), Some(9223372036854775808));
        assert!(
            repaired
                .rewrites
                .iter()
                .any(|item| item.detail == "integer string 9223372036854775808.0"),
            "{:?}",
            repaired.rewrites
        );

        let repaired = normalize(&json!("9223372036854775808"), &number).expect("number");
        assert_eq!(repaired.value.as_u64(), Some(9223372036854775808));
        assert!(repaired.value.as_i64().is_none());
        assert!(
            repaired
                .rewrites
                .iter()
                .any(|item| item.detail == "number string 9223372036854775808"),
            "{:?}",
            repaired.rewrites
        );

        let raw = json!("+-5");
        let repaired = normalize(&raw, &integer).expect("second sign");
        assert_eq!(repaired.value, raw);
        assert!(repaired.rewrites.is_empty());

        let repaired = normalize(&json!("01"), &integer).expect("leading zero");
        assert_eq!(repaired.value, "01");
        assert!(repaired.rewrites.is_empty());

        let repaired = normalize(&json!("9223372036854775807"), &integer).expect("i64 max");
        assert_eq!(repaired.value.as_i64(), Some(9223372036854775807));
        assert!(
            repaired
                .rewrites
                .iter()
                .any(|item| item.detail == "integer string 9223372036854775807")
        );

        let bounded = json!({"type": "integer", "maximum": 10});
        let err = normalize(&json!("9223372036854775809"), &bounded).expect_err("above maximum");
        assert!(matches!(err, RepairError::Ambiguous(_)), "{err:?}");
        assert!(err.to_string().contains("bounds"), "{err}");
    }

    #[test]
    fn large_integer_bounds_use_the_full_integer() {
        fn parsed(text: &str) -> Value {
            serde_json::from_str(text).expect(text)
        }
        fn assert_bounds(value: &str, schema: &str) {
            let err =
                normalize(&Value::String(value.to_string()), &parsed(schema)).expect_err(value);
            assert_eq!(
                err,
                RepairError::Ambiguous("coerced value is outside the schema bounds".to_string()),
                "{value} against {schema}"
            );
        }
        fn assert_excluded(value: &str, schema: &str) {
            let err =
                normalize(&Value::String(value.to_string()), &parsed(schema)).expect_err(value);
            assert_eq!(
                err,
                RepairError::Ambiguous("coerced value is excluded by not".to_string()),
                "{value} against {schema}"
            );
        }
        fn assert_number(value: &str, schema: &str) {
            let repaired =
                normalize(&Value::String(value.to_string()), &parsed(schema)).expect(value);
            assert_eq!(repaired.value, parsed(value), "{value} against {schema}");
        }

        assert_bounds(
            "9223372036854775807",
            r#"{"type":"integer","minimum":9223372036854775808}"#,
        );
        assert_bounds(
            "9007199254740993",
            r#"{"type":"integer","minimum":9223372036854777856}"#,
        );
        // -1e19 is below every i64. It must still reject, and it must
        // not hide a maximum that this integer can be compared with.
        assert_bounds("9007199254740993", r#"{"type":"integer","maximum":-1e19}"#);
        assert_bounds(
            "9007199254740993",
            r#"{"type":"integer","exclusiveMaximum":-1e19}"#,
        );
        assert_bounds(
            "9007199254740993.0",
            r#"{"type":"integer","maximum":-1e19}"#,
        );
        assert_bounds(
            "9007199254740993",
            r#"{"type":"integer","minimum":-1e19,"maximum":10}"#,
        );
        assert_bounds(
            "9223372036854775808",
            r#"{"type":"integer","maximum":-1e19}"#,
        );
        assert_bounds(
            "9223372036854775808",
            r#"{"type":"integer","minimum":-1e19,"maximum":10}"#,
        );
        assert_number("5", r#"{"type":"integer","minimum":-1e19}"#);
        assert_number("9007199254740993", r#"{"type":"integer","maximum":1e19}"#);
        assert_number(
            "9223372036854775808",
            r#"{"type":"integer","maximum":1e20}"#,
        );
        assert_number("9007199254740993", r#"{"type":"integer","maximum":"10"}"#);
        let schema = parsed(r#"{"type":"integer","minimum":-1e19,"maximum":10}"#);
        let err = repair_args(&RepairRequest::new(
            "read",
            "\"9007199254740993\"",
            Some(&schema),
        ))
        .expect_err("repair args");
        assert!(
            err.to_string().contains("outside the schema bounds"),
            "{err}"
        );
        // 1e18 is not an exact integer. An integer past 2^63 is still
        // above it, and it is still below 1e19.
        assert_bounds(
            "9223372036854775809",
            r#"{"type":"integer","maximum":1e18}"#,
        );
        assert_bounds(
            "9223372036854775809",
            r#"{"type":"integer","minimum":1e19}"#,
        );
        assert_bounds(
            "9223372036854775807",
            r#"{"type":"integer","maximum":1e18}"#,
        );
        assert_number(
            "9223372036854775809",
            r#"{"type":"integer","maximum":1e19}"#,
        );
        assert_number("9007199254740993", r#"{"type":"integer","maximum":1e18}"#);
        assert_number(
            "9223372036854775807",
            r#"{"type":"integer","minimum":1e18}"#,
        );
        assert_bounds(
            "18446744073709551615",
            r#"{"type":"integer","minimum":18446744073709551616}"#,
        );
        assert_number(
            "9223372036854775807",
            r#"{"type":"integer","exclusiveMaximum":9223372036854775808}"#,
        );
        assert_excluded(
            "5",
            r#"{"type":"integer","not":{"maximum":9223372036854775808}}"#,
        );
        assert_excluded(
            "9223372036854775808",
            r#"{"type":"integer","not":{"minimum":9223372036854775808}}"#,
        );

        assert_number(
            "9223372036854775808",
            r#"{"type":"integer","minimum":9223372036854775808}"#,
        );
        assert_bounds(
            "9223372036854775808",
            r#"{"type":"integer","minimum":9223372036854777856}"#,
        );
        assert_number(
            "18446744073709551615",
            r#"{"type":"integer","maximum":18446744073709551616}"#,
        );
        assert_number("5", r#"{"type":"integer","maximum":10}"#);
        assert_bounds("11", r#"{"type":"integer","maximum":10}"#);
    }

    #[test]
    fn dependent_schema_applies_when_the_property_is_present() {
        let schema = json!({
            "dependentSchemas": {
                "flag": {"properties": {"n": {"type": "integer"}}}
            }
        });
        let repaired = normalize(&json!({"flag": true, "n": "1"}), &schema).expect("present");
        assert_eq!(repaired.value["n"], 1);
        assert_eq!(repaired.value["flag"], true);

        let kept = normalize(&json!({"n": "1"}), &schema).expect("absent");
        assert_eq!(kept.value["n"], "1");
        assert!(kept.rewrites.is_empty());

        let dependencies = json!({
            "dependencies": {
                "flag": {"properties": {"n": {"type": "integer"}}}
            }
        });
        let repaired =
            normalize(&json!({"flag": true, "n": "2"}), &dependencies).expect("dependencies");
        assert_eq!(repaired.value["n"], 2);

        let names = json!({
            "dependencies": {"flag": ["n"]}
        });
        let kept = normalize(&json!({"flag": true}), &names).expect("names");
        assert!(kept.value.get("n").is_none());
        assert!(kept.rewrites.is_empty());

        let clash = json!({
            "dependentSchemas": {
                "flag": {"properties": {"n": {"type": "integer"}}},
                "other": {"properties": {"n": {"type": "boolean"}}}
            }
        });
        let kept =
            normalize(&json!({"flag": true, "other": true, "n": "1"}), &clash).expect("clash");
        assert_eq!(kept.value["n"], "1");
        assert!(kept.rewrites.is_empty());
    }

    #[test]
    fn dependent_schema_rejection_is_not_ok() {
        let schema = json!({
            "properties": {"flag": {"type": "boolean"}},
            "dependentSchemas": {
                "flag": {"properties": {"n": {"type": "integer", "maximum": 10}}}
            }
        });
        let err = normalize(&json!({"flag": "true", "n": "50"}), &schema).expect_err("past max");
        assert!(matches!(err, RepairError::Ambiguous(_)), "{err:?}");

        let repaired = normalize(&json!({"flag": "true", "n": "5"}), &schema).expect("inside");
        assert_eq!(repaired.value["flag"], true);
        assert_eq!(repaired.value["n"], 5);

        let kept = normalize(&json!({"n": "50"}), &schema).expect("absent");
        assert_eq!(kept.value["n"], "50");
        assert!(kept.value.get("flag").is_none());
        assert!(kept.rewrites.is_empty());
    }

    #[test]
    fn dependent_names_reject_a_coercion_that_omits_them() {
        let schema = json!({
            "properties": {"flag": {"type": "boolean"}},
            "dependentRequired": {"flag": ["n"]}
        });
        let err = normalize(&json!({"flag": "true"}), &schema).expect_err("missing");
        assert!(matches!(err, RepairError::Ambiguous(_)), "{err:?}");

        let repaired = normalize(&json!({"flag": "true", "n": 1}), &schema).expect("present");
        assert_eq!(repaired.value["flag"], true);
        assert_eq!(repaired.value["n"], 1);

        let already = normalize(&json!({"flag": true}), &schema).expect("already");
        assert_eq!(already.value["flag"], true);
        assert!(already.rewrites.is_empty());

        let dependencies = json!({
            "properties": {"flag": {"type": "boolean"}},
            "dependencies": {"flag": ["n"]}
        });
        let err = normalize(&json!({"flag": "true"}), &dependencies).expect_err("dependencies");
        assert!(matches!(err, RepairError::Ambiguous(_)), "{err:?}");
        let repaired =
            normalize(&json!({"flag": "true", "n": 1}), &dependencies).expect("dep present");
        assert_eq!(repaired.value["flag"], true);
    }

    #[test]
    fn property_names_reject_a_coercion_past_the_length() {
        let schema = json!({
            "additionalProperties": {"type": "integer"},
            "propertyNames": {"maxLength": 1}
        });
        let err = normalize(&json!({"ab": "1"}), &schema).expect_err("long");
        assert_eq!(
            err.to_string(),
            "coerced value has a property name outside the schema"
        );

        let repaired = normalize(&json!({"a": "1"}), &schema).expect("short");
        assert_eq!(repaired.value["a"], 1);

        let already = normalize(&json!({"ab": 1}), &schema).expect("already");
        assert_eq!(already.value["ab"], 1);
        assert!(already.rewrites.is_empty());

        let minimum = json!({
            "additionalProperties": {"type": "integer"},
            "propertyNames": {"minLength": 2}
        });
        let err = normalize(&json!({"a": "1"}), &minimum).expect_err("short name");
        assert!(matches!(err, RepairError::Ambiguous(_)), "{err:?}");
        let repaired = normalize(&json!({"ab": "1"}), &minimum).expect("long enough");
        assert_eq!(repaired.value["ab"], 1);
    }

    #[test]
    fn property_names_with_a_pattern_are_not_guessed() {
        let schema = json!({
            "additionalProperties": {"type": "integer"},
            "propertyNames": {"pattern": "^.$"}
        });
        let err = normalize(&json!({"ab": "1"}), &schema).expect_err("long");
        assert_eq!(err.to_string(), "propertyNames pattern does not match");
        let repaired = normalize(&json!({"a": "1"}), &schema).expect("short");
        assert_eq!(repaired.value["a"], 1);

        let err = normalize(&json!({"ab": 1}), &schema).expect_err("already");
        assert_eq!(err.to_string(), "propertyNames pattern does not match");

        let invalid = json!({
            "additionalProperties": {"type": "integer"},
            "propertyNames": {"pattern": "(?=a)"}
        });
        let err = normalize(&json!({"a": "1"}), &invalid).expect_err("invalid");
        assert_eq!(err.to_string(), "propertyNames pattern was not evaluated");

        let limited = json!({
            "additionalProperties": {"type": "integer"},
            "propertyNames": {"pattern": "^.{1,2}$", "maxLength": 1}
        });
        let err = normalize(&json!({"ab": "1"}), &limited).expect_err("length after match");
        assert_eq!(
            err.to_string(),
            "coerced value has a property name outside the schema"
        );
        let repaired = normalize(&json!({"a": "1"}), &limited).expect("short enough");
        assert_eq!(repaired.value["a"], 1);

        let format_schema = json!({
            "additionalProperties": {"type": "integer"},
            "propertyNames": {"format": "uuid"}
        });
        let err = normalize(&json!({"a": "1"}), &format_schema).expect_err("format");
        assert_eq!(err.to_string(), "propertyNames format was not evaluated");
    }

    #[test]
    fn property_names_not_with_a_pattern_is_not_guessed() {
        let schema = json!({
            "additionalProperties": {"type": "integer"},
            "propertyNames": {"not": {"pattern": "^a"}}
        });
        let err = normalize(&json!({"b": "1"}), &schema).expect_err("nested");
        assert_eq!(err.to_string(), "propertyNames pattern was not evaluated");

        let length = json!({
            "additionalProperties": {"type": "integer"},
            "propertyNames": {"not": {"maxLength": 1}}
        });
        let err = normalize(&json!({"a": "1"}), &length).expect_err("short excluded");
        assert!(matches!(err, RepairError::Ambiguous(_)), "{err:?}");
        let repaired = normalize(&json!({"ab": "1"}), &length).expect("longer");
        assert_eq!(repaired.value["ab"], 1);
    }

    #[test]
    fn unevaluated_properties_false_drops_one_unknown_key() {
        let schema = json!({
            "properties": {"a": {"type": "integer"}},
            "unevaluatedProperties": false
        });
        let repaired = normalize(&json!({"a": "1", "b": 2}), &schema).expect("drop");
        assert_eq!(repaired.value, json!({"a": 1}));

        let err = normalize(&json!({"b": "1"}), &schema).expect_err("only");
        assert!(matches!(err, RepairError::Ambiguous(_)), "{err:?}");

        let err = normalize(&json!({"a": "1", "b": 2, "c": 3}), &schema).expect_err("two");
        assert!(matches!(err, RepairError::Ambiguous(_)), "{err:?}");

        let repaired = normalize(&json!({"a": "1"}), &schema).expect("known");
        assert_eq!(repaired.value, json!({"a": 1}));

        let patterned = json!({
            "properties": {"a": {"type": "integer"}},
            "patternProperties": {"^x-": {"type": "string"}},
            "unevaluatedProperties": false
        });
        let repaired = normalize(&json!({"a": "1", "x-note": "hi"}), &patterned).expect("pattern");
        assert_eq!(repaired.value, json!({"a": 1, "x-note": "hi"}));

        let already = normalize(&json!({"a": 1, "b": 2}), &schema).expect("already");
        assert_eq!(already.value, json!({"a": 1}));
        assert!(
            already
                .rewrites
                .iter()
                .any(|rewrite| rewrite.detail.contains("dropped"))
        );
    }

    #[test]
    fn applicator_field_survives_unevaluated_properties() {
        let schema = json!({
            "type": "object",
            "properties": {"path": {"type": "string"}},
            "unevaluatedProperties": false,
            "allOf": [{"properties": {"line": {"type": "integer"}}}]
        });
        let repaired = repair_args(&RepairRequest {
            tool_name: "probe",
            raw: r#"{"path":"a.rs","line":"3"}"#,
            schema: Some(&schema),
            options: RepairOptions::default(),
        })
        .expect("repair");
        assert_eq!(repaired.value, json!({"path": "a.rs", "line": 3}));
        assert!(
            repaired
                .rewrites
                .iter()
                .any(|item| item.detail == "integer string 3")
        );
        assert!(
            !repaired
                .rewrites
                .iter()
                .any(|item| item.kind == RewriteKind::DroppedUnknown)
        );

        let repaired = normalize(&json!({"path": "a.rs", "line": 3}), &schema).expect("already");
        assert_eq!(repaired.value, json!({"path": "a.rs", "line": 3}));
        assert!(
            !repaired
                .rewrites
                .iter()
                .any(|item| item.kind == RewriteKind::DroppedUnknown)
        );

        let nested = json!({
            "type": "object",
            "properties": {
                "args": {
                    "type": "object",
                    "properties": {"path": {"type": "string"}},
                    "unevaluatedProperties": false,
                    "allOf": [{"properties": {"line": {"type": "integer"}}}]
                }
            }
        });
        let repaired =
            normalize(&json!({"args": {"path": "a.rs", "line": "3"}}), &nested).expect("nested");
        assert_eq!(repaired.value, json!({"args": {"path": "a.rs", "line": 3}}));

        let both = json!({
            "type": "object",
            "properties": {"path": {"type": "string"}},
            "unevaluatedProperties": false,
            "allOf": [
                {"properties": {"line": {"type": "integer"}}},
                {"properties": {"col": {"type": "integer"}}}
            ]
        });
        let repaired =
            normalize(&json!({"path": "a.rs", "line": "3", "col": "4"}), &both).expect("both");
        assert_eq!(repaired.value, json!({"path": "a.rs", "line": 3, "col": 4}));

        let any = json!({
            "type": "object",
            "properties": {"path": {"type": "string"}},
            "unevaluatedProperties": false,
            "anyOf": [
                {"properties": {"line": {"type": "integer"}}, "required": ["line"]},
                {"properties": {"col": {"type": "integer"}}, "required": ["col"]}
            ]
        });
        let repaired = normalize(&json!({"path": "a.rs", "line": "3"}), &any).expect("anyOf");
        assert_eq!(repaired.value, json!({"path": "a.rs", "line": 3}));

        let one = json!({
            "type": "object",
            "properties": {"path": {"type": "string"}},
            "unevaluatedProperties": false,
            "oneOf": [
                {"properties": {"line": {"type": "integer"}}, "required": ["line"]},
                {"properties": {"col": {"type": "integer"}}, "required": ["col"]}
            ]
        });
        let repaired = normalize(&json!({"path": "a.rs", "line": "3"}), &one).expect("oneOf");
        assert_eq!(repaired.value, json!({"path": "a.rs", "line": 3}));

        let conditional = json!({
            "type": "object",
            "properties": {"path": {"type": "string"}},
            "unevaluatedProperties": false,
            "if": {"properties": {"path": {"const": "a.rs"}}},
            "then": {"properties": {"line": {"type": "integer"}}},
            "else": {"properties": {"col": {"type": "integer"}}}
        });
        let repaired =
            normalize(&json!({"path": "a.rs", "line": "3"}), &conditional).expect("then");
        assert_eq!(repaired.value, json!({"path": "a.rs", "line": 3}));
        let on_if = json!({
            "type": "object",
            "properties": {"path": {"type": "string"}},
            "unevaluatedProperties": false,
            "if": {"properties": {"line": {"type": "integer"}}},
            "then": {}
        });
        let repaired = normalize(&json!({"path": "a.rs", "line": "3"}), &on_if).expect("if");
        assert_eq!(repaired.value, json!({"path": "a.rs", "line": 3}));
        let repaired = normalize(&json!({"path": "b.rs", "col": "4"}), &conditional).expect("else");
        assert_eq!(repaired.value, json!({"path": "b.rs", "col": 4}));
        // `then` did not apply, so `line` was not evaluated.
        let repaired =
            normalize(&json!({"path": "b.rs", "line": "3"}), &conditional).expect("unevaluated");
        assert_eq!(repaired.value, json!({"path": "b.rs"}));

        let aliased = json!({
            "type": "object",
            "properties": {"mode": {"type": "string"}},
            "unevaluatedProperties": false,
            "allOf": [{
                "properties": {"path": {"type": "string", "x-aliases": ["file"]}}
            }]
        });
        let repaired = normalize(&json!({"mode": "r", "file": "a.rs"}), &aliased).expect("alias");
        assert_eq!(repaired.value, json!({"mode": "r", "path": "a.rs"}));

        let alias_only = json!({
            "properties": {"path": {"type": "string"}},
            "unevaluatedProperties": false,
            "allOf": [{
                "properties": {"path": {"x-aliases": ["file"]}}
            }]
        });
        let repaired = normalize(&json!({"file": "a.rs"}), &alias_only).expect("alias only");
        assert_eq!(repaired.value, json!({"path": "a.rs"}));

        let repaired =
            normalize(&json!({"path": "a.rs", "line": "3", "note": 1}), &schema).expect("junk");
        assert_eq!(repaired.value, json!({"path": "a.rs", "line": 3}));
        assert!(
            repaired
                .rewrites
                .iter()
                .any(|item| item.detail.contains("dropped unknown key note"))
        );

        let err = normalize(
            &json!({"path": "a.rs", "line": "3", "note": 1, "extra": 2}),
            &schema,
        )
        .expect_err("two junk");
        assert_eq!(
            err.to_string(),
            "unknown keys 'extra' and 'note' and unevaluatedProperties is false"
        );

        let patterned = json!({
            "type": "object",
            "properties": {"path": {"type": "string"}},
            "unevaluatedProperties": false,
            "allOf": [{
                "properties": {"line": {"type": "integer"}},
                "patternProperties": {"^x-": {"type": "string"}}
            }]
        });
        let repaired = normalize(&json!({"path": "a.rs", "line": "3"}), &patterned).expect("named");
        assert_eq!(repaired.value, json!({"path": "a.rs", "line": 3}));
        let err =
            normalize(&json!({"path": "a.rs", "note": "hi"}), &patterned).expect_err("pattern");
        assert!(
            err.to_string().contains("evaluated by patternProperties"),
            "{err}"
        );

        let bounded = json!({
            "type": "object",
            "properties": {"path": {"type": "string"}},
            "unevaluatedProperties": false,
            "allOf": [{"properties": {"line": {"type": "integer", "maximum": 2}}}]
        });
        let err = normalize(&json!({"path": "a.rs", "line": "9"}), &bounded).expect_err("string");
        assert!(err.to_string().contains("bounds"), "{err}");
        let err = normalize(&json!({"path": "a.rs", "line": 9}), &bounded).expect_err("number");
        assert!(err.to_string().contains("does not accept"), "{err}");

        let sized = json!({
            "type": "object",
            "properties": {"path": {"type": "string"}},
            "unevaluatedProperties": false,
            "maxProperties": 1,
            "allOf": [{"properties": {"line": {"type": "integer"}}}]
        });
        let err = normalize(&json!({"path": "a.rs", "line": "3"}), &sized).expect_err("size");
        assert!(err.to_string().contains("size"), "{err}");

        let dependent = json!({
            "type": "object",
            "properties": {"path": {"type": "string"}},
            "unevaluatedProperties": false,
            "dependentSchemas": {
                "path": {"properties": {"line": {"type": "integer"}}}
            }
        });
        let repaired =
            normalize(&json!({"path": "a.rs", "line": "3"}), &dependent).expect("dependent");
        assert_eq!(repaired.value, json!({"path": "a.rs", "line": 3}));
        let limited = json!({
            "type": "object",
            "properties": {"path": {"type": "string"}},
            "unevaluatedProperties": false,
            "dependentSchemas": {
                "path": {"properties": {"line": {"type": "integer", "maximum": 2}}}
            }
        });
        let err =
            normalize(&json!({"path": "a.rs", "line": "9"}), &limited).expect_err("dependent max");
        assert!(err.to_string().contains("bounds"), "{err}");

        let duplicate = json!({
            "type": "object",
            "properties": {"path": {"type": "string"}},
            "unevaluatedProperties": false,
            "anyOf": [
                {"properties": {"line": {"type": "integer"}}},
                {"properties": {"line": {"type": "integer"}}}
            ]
        });
        let repaired =
            normalize(&json!({"path": "a.rs", "line": "3"}), &duplicate).expect("two anyOf");
        assert_eq!(repaired.value, json!({"path": "a.rs", "line": "3"}));
        assert!(repaired.rewrites.is_empty());

        let rival = json!({
            "type": "object",
            "properties": {"path": {"type": "string"}},
            "unevaluatedProperties": false,
            "oneOf": [
                {"properties": {"line": {"type": "integer"}}},
                {"properties": {"line": {"type": "integer"}}}
            ]
        });
        let err = normalize(&json!({"path": "a.rs", "line": "3"}), &rival).expect_err("two oneOf");
        assert!(err.to_string().contains("more than one"), "{err}");

        let items = json!({
            "unevaluatedItems": false,
            "allOf": [{"prefixItems": [{"type": "integer"}, {"type": "integer"}]}]
        });
        let repaired = normalize(&json!(["1", "2"]), &items).expect("items");
        assert_eq!(repaired.value, json!([1, 2]));
    }

    #[test]
    fn unresolved_ref_blocks_an_unknown_key_drop() {
        fn expect_ref(schema: &Value) {
            let err =
                normalize(&json!({"path": "a", "line": 3}), schema).expect_err("unresolved ref");
            assert_eq!(
                err.to_string(),
                "unknown key 'line' may be evaluated by an unresolved ref"
            );
        }

        expect_ref(&json!({
            "type": "object",
            "properties": {"path": {"type": "string"}},
            "unevaluatedProperties": false,
            "allOf": [{"$ref": "#/$defs/x"}]
        }));
        expect_ref(&json!({
            "type": "object",
            "properties": {"path": {"type": "string"}},
            "unevaluatedProperties": false,
            "anyOf": [{"$ref": "#/$defs/x"}]
        }));
        expect_ref(&json!({
            "type": "object",
            "properties": {"path": {"type": "string"}},
            "unevaluatedProperties": false,
            "$ref": "#/$defs/x"
        }));
        expect_ref(&json!({
            "type": "object",
            "properties": {"path": {"type": "string"}},
            "unevaluatedProperties": false,
            "allOf": [{"$dynamicRef": "#/$defs/x"}]
        }));
        expect_ref(&json!({
            "type": "object",
            "properties": {"path": {"type": "string"}},
            "additionalProperties": false,
            "allOf": [{"$ref": "#/$defs/x"}]
        }));
        expect_ref(&json!({
            "type": "object",
            "properties": {"path": {"type": "string"}},
            "unevaluatedProperties": false,
            "oneOf": [{"$ref": "#/$defs/x"}]
        }));
        expect_ref(&json!({
            "type": "object",
            "properties": {"path": {"type": "string"}},
            "unevaluatedProperties": false,
            "if": {"$ref": "#/$defs/x"}
        }));
        expect_ref(&json!({
            "type": "object",
            "properties": {"path": {"type": "string"}},
            "unevaluatedProperties": false,
            "dependentSchemas": {"mode": {"$ref": "#/$defs/x"}}
        }));

        let kept = json!({
            "type": "object",
            "properties": {"path": {"type": "string"}},
            "unevaluatedProperties": false,
            "allOf": [{
                "properties": {"line": {"type": "integer"}},
                "$ref": "#/$defs/x"
            }]
        });
        let repaired = normalize(&json!({"path": "a", "line": 3}), &kept).expect("evaluated");
        assert_eq!(repaired.value, json!({"path": "a", "line": 3}));
        assert!(
            repaired
                .rewrites
                .iter()
                .all(|item| item.kind != RewriteKind::DroppedUnknown)
        );
        let err = normalize(&json!({"path": "a", "line": 3, "note": 1}), &kept).expect_err("other");
        assert_eq!(
            err.to_string(),
            "unknown key 'note' may be evaluated by an unresolved ref"
        );

        let defs_only = json!({
            "type": "object",
            "properties": {"path": {"type": "string"}},
            "unevaluatedProperties": false,
            "$defs": {"x": {"$ref": "#/$defs/y"}}
        });
        let repaired = normalize(&json!({"path": "a", "line": 3}), &defs_only).expect("defs");
        assert_eq!(repaired.value, json!({"path": "a"}));
        assert!(
            repaired
                .rewrites
                .iter()
                .any(|item| item.kind == RewriteKind::DroppedUnknown)
        );

        let inside_property = json!({
            "type": "object",
            "properties": {"path": {"$ref": "#/$defs/x"}},
            "unevaluatedProperties": false
        });
        let repaired =
            normalize(&json!({"path": "a", "line": 3}), &inside_property).expect("property ref");
        assert_eq!(repaired.value, json!({"path": "a"}));

        let patterned = json!({
            "type": "object",
            "properties": {"path": {"type": "string"}},
            "unevaluatedProperties": false,
            "allOf": [{
                "properties": {"line": {"type": "integer"}},
                "patternProperties": {"^x-": {"type": "string"}},
                "$ref": "#/$defs/x"
            }]
        });
        let err = normalize(&json!({"path": "a", "note": "hi"}), &patterned).expect_err("pattern");
        assert!(
            err.to_string().contains("evaluated by patternProperties"),
            "{err}"
        );
    }

    #[test]
    fn applicator_field_is_not_dropped_for_additional_properties() {
        let schema = json!({
            "type": "object",
            "properties": {"path": {"type": "string"}},
            "additionalProperties": false,
            "allOf": [{"properties": {"line": {"type": "integer"}}}]
        });
        let err = normalize(&json!({"path": "a.rs", "line": "3"}), &schema).expect_err("named");
        assert!(
            err.to_string().contains("additionalProperties")
                && err.to_string().contains("named by a schema branch"),
            "{err}"
        );

        let repaired = normalize(&json!({"path": "a.rs", "note": 1}), &schema).expect("junk");
        assert_eq!(repaired.value, json!({"path": "a.rs"}));

        let err = normalize(&json!({"path": "a.rs", "line": "3", "note": 1}), &schema)
            .expect_err("named and junk");
        assert!(
            err.to_string().contains("named by a schema branch"),
            "{err}"
        );

        let patterned = json!({
            "type": "object",
            "properties": {"path": {"type": "string"}},
            "additionalProperties": false,
            "allOf": [{"patternProperties": {"^x-": {"type": "string"}}}]
        });
        let err =
            normalize(&json!({"path": "a.rs", "note": "hi"}), &patterned).expect_err("pattern");
        assert!(
            err.to_string().contains("evaluated by patternProperties"),
            "{err}"
        );

        let both = json!({
            "type": "object",
            "properties": {"path": {"type": "string"}},
            "additionalProperties": false,
            "unevaluatedProperties": false,
            "allOf": [{"properties": {"line": {"type": "integer"}}}]
        });
        let err = normalize(&json!({"path": "a.rs", "line": "3"}), &both).expect_err("both");
        assert!(err.to_string().contains("additionalProperties"), "{err}");

        let conditional = json!({
            "type": "object",
            "properties": {"path": {"type": "string"}},
            "additionalProperties": false,
            "if": {"properties": {"path": {"const": "a.rs"}}},
            "then": {"properties": {"line": {"type": "integer"}}}
        });
        let err = normalize(&json!({"path": "a.rs", "line": "3"}), &conditional).expect_err("then");
        assert!(
            err.to_string().contains("named by a schema branch"),
            "{err}"
        );
    }

    #[test]
    fn unevaluated_items_false_rejects_an_extra_element() {
        let prefix = json!({
            "prefixItems": [{"type": "integer"}],
            "unevaluatedItems": false
        });
        let err = normalize(&json!(["1", 2]), &prefix).expect_err("extra");
        assert!(matches!(err, RepairError::Ambiguous(_)), "{err:?}");
        let repaired = normalize(&json!(["1"]), &prefix).expect("one");
        assert_eq!(repaired.value, json!([1]));

        let tuple = json!({
            "items": [{"type": "integer"}],
            "unevaluatedItems": false
        });
        let err = normalize(&json!(["1", "no"]), &tuple).expect_err("tuple extra");
        assert!(matches!(err, RepairError::Ambiguous(_)), "{err:?}");

        let every = json!({
            "items": {"type": "integer"},
            "unevaluatedItems": false
        });
        let repaired = normalize(&json!(["1", "2"]), &every).expect("items evaluates all");
        assert_eq!(repaired.value, json!([1, 2]));

        let closed = json!({"items": false});
        let err = normalize(&json!([1]), &closed).expect_err("items false");
        assert!(matches!(err, RepairError::Ambiguous(_)), "{err:?}");
        let repaired = normalize(&json!([]), &closed).expect("empty");
        assert_eq!(repaired.value, json!([]));
        assert!(repaired.rewrites.is_empty());

        let bare = json!({"unevaluatedItems": false});
        let err = normalize(&json!([1]), &bare).expect_err("bare");
        assert!(matches!(err, RepairError::Ambiguous(_)), "{err:?}");
        let repaired = normalize(&json!([]), &bare).expect("bare empty");
        assert_eq!(repaired.value, json!([]));

        let already = normalize(&json!([1, 2]), &prefix).expect_err("already extra");
        assert!(matches!(already, RepairError::Ambiguous(_)), "{already:?}");

        let allowed = json!({
            "prefixItems": [{"type": "integer"}],
            "items": true,
            "unevaluatedItems": false
        });
        let repaired = normalize(&json!(["1", 2]), &allowed).expect("items true");
        assert_eq!(repaired.value, json!([1, 2]));

        let additional = json!({
            "items": [{"type": "integer"}],
            "additionalItems": true,
            "unevaluatedItems": false
        });
        let repaired = normalize(&json!(["1", "x"]), &additional).expect("additional true");
        assert_eq!(repaired.value, json!([1, "x"]));
    }

    #[test]
    fn size_limits_reject_a_coercion_past_the_bound() {
        let props = json!({
            "properties": {
                "a": {"type": "integer"},
                "c": {"type": "integer"}
            },
            "maxProperties": 1
        });
        let err = normalize(&json!({"a": "1", "c": "2"}), &props).expect_err("properties");
        assert!(matches!(err, RepairError::Ambiguous(_)), "{err:?}");
        let already = normalize(&json!({"a": 1, "c": 2}), &props).expect("already");
        assert_eq!(already.value["a"], 1);
        assert!(already.rewrites.is_empty());

        let dropped = json!({
            "properties": {"a": {"type": "integer"}},
            "additionalProperties": false,
            "maxProperties": 1
        });
        let repaired = normalize(&json!({"a": "1", "b": 2}), &dropped).expect("drop");
        assert_eq!(repaired.value, json!({"a": 1}));

        let items = json!({
            "items": {"type": "integer"},
            "maxItems": 1
        });
        let err = normalize(&json!(["1", "2"]), &items).expect_err("items");
        assert!(matches!(err, RepairError::Ambiguous(_)), "{err:?}");
        let repaired = normalize(&json!(["1"]), &items).expect("one");
        assert_eq!(repaired.value, json!([1]));

        let short = json!({
            "items": {"type": "integer"},
            "minItems": 2
        });
        let err = normalize(&json!(["1"]), &short).expect_err("short");
        assert!(matches!(err, RepairError::Ambiguous(_)), "{err:?}");
        let repaired = normalize(&json!(["1", "2"]), &short).expect("long enough");
        assert_eq!(repaired.value, json!([1, 2]));
    }

    #[test]
    fn nested_exact_float_matches_one_const_number() {
        let schema = json!({"const": {"a": 1}});
        let value: serde_json::Value = serde_json::from_str(r#"{"a": 1.0}"#).unwrap();
        let repaired = normalize(&value, &schema).expect("nested");
        assert_eq!(repaired.value["a"], 1);
        assert!(
            repaired
                .rewrites
                .iter()
                .any(|rewrite| rewrite.detail.contains("const"))
        );

        let row = json!({"const": [1, 2]});
        let value: serde_json::Value = serde_json::from_str("[1.0, 2.0]").unwrap();
        let repaired = normalize(&value, &row).expect("row");
        assert_eq!(repaired.value, json!([1, 2]));

        let both = json!({"enum": [{"a": 1}, {"a": 1.0}]});
        let value: serde_json::Value = serde_json::from_str(r#"{"a": 1.0}"#).unwrap();
        let kept = normalize(&value, &both).expect("both");
        assert_eq!(kept.value["a"].as_f64(), Some(1.0));
        assert!(kept.rewrites.is_empty());

        let already = normalize(&json!({"a": 1}), &schema).expect("already");
        assert_eq!(already.value["a"], 1);
        assert!(already.rewrites.is_empty());
    }

    #[test]
    fn const_object_coerces_when_one_member_matches() {
        let schema = json!({"enum": [{"a": 1}, {"a": 2}]});
        let repaired = normalize(&json!({"a": "1"}), &schema).expect("one");
        assert_eq!(repaired.value, json!({"a": 1}));
        let kept = normalize(&json!({"a": "3"}), &schema).expect("none");
        assert_eq!(kept.value["a"], "3");
        assert!(kept.rewrites.is_empty());

        let both = json!({"enum": [{"a": 1}, {"a": "1"}]});
        let kept = normalize(&json!({"a": "1"}), &both).expect("both");
        assert_eq!(kept.value["a"], "1");
        assert!(kept.rewrites.is_empty());

        let row = json!({"const": [1, true]});
        let repaired = normalize(&json!(["1", "true"]), &row).expect("row");
        assert_eq!(repaired.value, json!([1, true]));

        let already = normalize(&json!({"a": 1}), &schema).expect("already");
        assert_eq!(already.value, json!({"a": 1}));
        assert!(already.rewrites.is_empty());

        let typed = json!({
            "type": "object",
            "properties": {"a": {"type": "integer"}},
            "enum": [{"a": 1}, {"a": 2}]
        });
        let err = normalize(&json!({"a": "3"}), &typed).expect_err("outside");
        assert!(matches!(err, RepairError::Ambiguous(_)), "{err:?}");
    }

    #[test]
    fn contains_rejects_a_coercion_that_drops_the_match() {
        let dropped = json!({
            "type": "array",
            "items": {"type": "integer"},
            "contains": {"const": "1"}
        });
        let err = normalize(&json!(["1"]), &dropped).expect_err("dropped");
        assert!(matches!(err, RepairError::Ambiguous(_)), "{err:?}");

        let made = json!({
            "type": "array",
            "items": {"type": "integer"},
            "contains": {"const": 1}
        });
        let repaired = normalize(&json!(["1"]), &made).expect("made");
        assert_eq!(repaired.value, json!([1]));
        let already = normalize(&json!([1]), &made).expect("already");
        assert_eq!(already.value, json!([1]));
        assert!(already.rewrites.is_empty());

        let capped = json!({
            "type": "array",
            "items": {"type": "integer"},
            "contains": {"const": 1},
            "maxContains": 1
        });
        let err = normalize(&json!(["1", "1"]), &capped).expect_err("two");
        assert!(matches!(err, RepairError::Ambiguous(_)), "{err:?}");
        let repaired = normalize(&json!(["1", "2"]), &capped).expect("one");
        assert_eq!(repaired.value, json!([1, 2]));

        let at_least = json!({
            "type": "array",
            "items": {"type": "integer"},
            "contains": {"const": 1},
            "minContains": 2
        });
        let err = normalize(&json!(["1", "2"]), &at_least).expect_err("need two");
        assert!(matches!(err, RepairError::Ambiguous(_)), "{err:?}");
        let repaired = normalize(&json!(["1", "1"]), &at_least).expect("two ones");
        assert_eq!(repaired.value, json!([1, 1]));

        let optional = json!({
            "type": "array",
            "items": {"type": "integer"},
            "contains": {"const": 1},
            "minContains": 0
        });
        let repaired = normalize(&json!(["2"]), &optional).expect("optional");
        assert_eq!(repaired.value, json!([2]));

        let branches = json!({
            "allOf": [
                {"items": {"type": "integer"}},
                {"contains": {"const": "1"}}
            ]
        });
        let err = normalize(&json!(["1"]), &branches).expect_err("allof");
        assert!(err.to_string().contains("misses contains"), "{err}");
    }

    #[test]
    fn max_contains_is_not_reported_as_a_miss() {
        let miss_const = json!({
            "type": "array",
            "items": {"type": "integer"},
            "contains": {"const": "1"}
        });
        let err = normalize(&json!(["1"]), &miss_const).expect_err("const string");
        assert!(err.to_string().contains("misses contains"), "{err}");

        let miss_max = json!({
            "type": "array",
            "items": {"type": "integer"},
            "contains": {"maximum": 3}
        });
        let err = normalize(&json!(["9"]), &miss_max).expect_err("above maximum");
        assert!(err.to_string().contains("misses contains"), "{err}");

        let capped = json!({
            "type": "array",
            "items": {"type": "integer"},
            "contains": {"const": 1},
            "maxContains": 1
        });
        let err = normalize(&json!(["1", "1"]), &capped).expect_err("two consts");
        assert!(err.to_string().contains("outside maxContains"), "{err}");

        let bounded = json!({
            "type": "array",
            "items": {"type": "integer"},
            "contains": {"anyOf": [{"maximum": 3}, {"minimum": 10}]},
            "maxContains": 1
        });
        let err = normalize(&json!(["2", "1"]), &bounded).expect_err("two bounds");
        assert!(err.to_string().contains("outside maxContains"), "{err}");

        let patterned = json!({
            "type": "array",
            "items": {"type": "integer"},
            "contains": {"anyOf": [{"maximum": 3}, {"pattern": "^a"}]},
            "maxContains": 1
        });
        let err = normalize(&json!(["2", "1", "9"]), &patterned).expect_err("pattern overflow");
        assert!(err.to_string().contains("outside maxContains"), "{err}");

        let objects = json!({
            "type": "array",
            "items": {"type": "object", "properties": {"n": {"type": "integer"}}},
            "contains": {"properties": {"n": {"anyOf": [{"maximum": 3}]}}},
            "maxContains": 1
        });
        let err = normalize(&json!([{"n": "1"}, {"n": "2"}]), &objects).expect_err("two objects");
        assert!(err.to_string().contains("outside maxContains"), "{err}");

        let nested = json!({
            "type": "array",
            "items": {"type": "array", "items": {"type": "integer"}},
            "contains": {"items": {"anyOf": [{"maximum": 3}]}},
            "maxContains": 0
        });
        let err = normalize(&json!([["2"]]), &nested).expect_err("max zero");
        assert!(err.to_string().contains("outside maxContains"), "{err}");
    }

    #[test]
    fn closed_object_names_the_keys_it_refused() {
        let extras = json!({
            "type": "object",
            "properties": {"path": {"type": "string"}},
            "additionalProperties": false
        });
        let err = normalize(&json!({"path": "a.rs", "extra": 1, "other": 2}), &extras)
            .expect_err("two unknown");
        assert_eq!(
            err.to_string(),
            "unknown keys 'extra' and 'other' and additionalProperties is false"
        );

        let required = json!({
            "type": "object",
            "properties": {"path": {"type": "string"}},
            "required": ["path"],
            "additionalProperties": false
        });
        let err = normalize(&json!({"extra": 1}), &required).expect_err("missing path");
        assert_eq!(
            err.to_string(),
            "unknown key 'extra' and required key 'path' is missing"
        );
    }

    #[test]
    fn applicator_honors_a_constraint_on_every_branch() {
        let bounds = json!({
            "allOf": [{"type": "integer"}, {"minimum": 0}]
        });
        let err = normalize(&json!("-1"), &bounds).expect_err("below");
        assert!(
            err.to_string().contains("outside the schema bounds"),
            "{err}"
        );
        let repaired = normalize(&json!("1"), &bounds).expect("inside");
        assert_eq!(repaired.value, 1);
        let already = normalize(&json!(-1), &bounds).expect("already outside");
        assert_eq!(already.value, -1);
        assert!(already.rewrites.is_empty());

        let excluded = json!({
            "allOf": [{"type": "integer"}, {"not": {"const": 1}}]
        });
        let err = normalize(&json!("1"), &excluded).expect_err("excluded");
        assert!(err.to_string().contains("excluded by not"), "{err}");
        let repaired = normalize(&json!("2"), &excluded).expect("other");
        assert_eq!(repaired.value, 2);

        let sides = json!({
            "oneOf": [
                {"type": "integer", "minimum": 0},
                {"type": "integer", "maximum": -1}
            ]
        });
        let repaired = normalize(&json!("1"), &sides).expect("positive");
        assert_eq!(repaired.value, 1);
        let repaired = normalize(&json!("-5"), &sides).expect("negative");
        assert_eq!(repaired.value, -5);

        let branch = json!({
            "if": {"type": "integer", "minimum": 0},
            "else": {"type": "integer", "maximum": -1}
        });
        let repaired = normalize(&json!("4"), &branch).expect("if");
        assert_eq!(repaired.value, 4);
        let repaired = normalize(&json!("-2"), &branch).expect("else");
        assert_eq!(repaired.value, -2);
    }

    #[test]
    fn unique_items_rejects_a_coercion_that_makes_duplicates() {
        let schema = json!({
            "type": "array",
            "items": {"type": "integer"},
            "uniqueItems": true
        });
        let err = normalize(&json!(["1", 1]), &schema).expect_err("duplicate");
        assert!(matches!(err, RepairError::Ambiguous(_)), "{err:?}");
        let repaired = normalize(&json!(["1", "2"]), &schema).expect("distinct");
        assert_eq!(repaired.value, json!([1, 2]));
        let kept = normalize(&json!([1, 1]), &schema).expect("already");
        assert_eq!(kept.value, json!([1, 1]));
        assert!(kept.rewrites.is_empty());
    }

    #[test]
    fn decimal_multiple_of_rejects_a_coercion_that_does_not_divide() {
        let schema = json!({"type": "number", "multipleOf": 0.5});
        let err = normalize(&json!("1.25"), &schema).expect_err("quarter");
        assert!(matches!(err, RepairError::Ambiguous(_)), "{err:?}");
        let repaired = normalize(&json!("1.5"), &schema).expect("half");
        assert_eq!(repaired.value.as_f64(), Some(1.5));
        let repaired = normalize(&json!("-1.5"), &schema).expect("negative");
        assert_eq!(repaired.value.as_f64(), Some(-1.5));

        let kept = normalize(&json!(1.25), &schema).expect("already");
        assert_eq!(kept.value.as_f64(), Some(1.25));
        assert!(kept.rewrites.is_empty());

        let property = json!({
            "properties": {"n": {"type": "number", "multipleOf": 0.25}}
        });
        let repaired = normalize(&json!({"n": "1.25"}), &property).expect("quarter fits");
        assert_eq!(repaired.value["n"].as_f64(), Some(1.25));
        let bad = json!({
            "properties": {"n": {"type": "number", "multipleOf": 0.5}}
        });
        let err = normalize(&json!({"n": "1.75"}), &bad).expect_err("not half");
        assert!(matches!(err, RepairError::Ambiguous(_)), "{err:?}");
    }

    #[test]
    fn multiple_of_rejects_a_coercion_that_is_not_a_multiple() {
        let schema = json!({"type": "integer", "multipleOf": 2});
        let err = normalize(&json!("3"), &schema).expect_err("odd");
        assert!(matches!(err, RepairError::Ambiguous(_)), "{err:?}");
        let err = normalize(&json!("-3"), &schema).expect_err("negative");
        assert!(matches!(err, RepairError::Ambiguous(_)), "{err:?}");
        let repaired = normalize(&json!("4"), &schema).expect("even");
        assert_eq!(repaired.value, 4);
        let repaired = normalize(&json!("-2"), &schema).expect("neg even");
        assert_eq!(repaired.value, -2);
        let repaired = normalize(&json!("0"), &schema).expect("zero");
        assert_eq!(repaired.value, 0);
        let kept = normalize(&json!(3), &schema).expect("already");
        assert_eq!(kept.value, 3);
        assert!(kept.rewrites.is_empty());

        let zero = json!({"type": "integer", "multipleOf": 0});
        let repaired = normalize(&json!("3"), &zero).expect("zero multiple");
        assert_eq!(repaired.value, 3);

        let property = json!({
            "properties": {"n": {"type": "integer", "multipleOf": 2}}
        });
        let err = normalize(&json!({"n": "5"}), &property).expect_err("property");
        assert!(matches!(err, RepairError::Ambiguous(_)), "{err:?}");
    }

    #[test]
    fn numeric_bounds_reject_a_coercion_outside_the_range() {
        let schema = json!({"type": "integer", "minimum": 0, "maximum": 10});
        let err = normalize(&json!("-1"), &schema).expect_err("below");
        assert!(matches!(err, RepairError::Ambiguous(_)), "{err:?}");
        let err = normalize(&json!("11"), &schema).expect_err("above");
        assert!(matches!(err, RepairError::Ambiguous(_)), "{err:?}");
        let repaired = normalize(&json!("0"), &schema).expect("zero");
        assert_eq!(repaired.value, 0);
        let repaired = normalize(&json!("10"), &schema).expect("ten");
        assert_eq!(repaired.value, 10);
        let kept = normalize(&json!(-1), &schema).expect("already");
        assert_eq!(kept.value, -1);
        assert!(kept.rewrites.is_empty());

        let exclusive = json!({
            "type": "integer",
            "exclusiveMinimum": 0,
            "exclusiveMaximum": 10
        });
        let err = normalize(&json!("0"), &exclusive).expect_err("exclusive min");
        assert!(matches!(err, RepairError::Ambiguous(_)), "{err:?}");
        let err = normalize(&json!("10"), &exclusive).expect_err("exclusive max");
        assert!(matches!(err, RepairError::Ambiguous(_)), "{err:?}");
        let repaired = normalize(&json!("1"), &exclusive).expect("inside");
        assert_eq!(repaired.value, 1);

        let draft4 = json!({
            "type": "integer",
            "minimum": 0,
            "exclusiveMinimum": true
        });
        let err = normalize(&json!("0"), &draft4).expect_err("draft4");
        assert!(matches!(err, RepairError::Ambiguous(_)), "{err:?}");
        let repaired = normalize(&json!("1"), &draft4).expect("above zero");
        assert_eq!(repaired.value, 1);

        let property = json!({
            "properties": {"n": {"type": "number", "maximum": 1}}
        });
        let err = normalize(&json!({"n": "1.5"}), &property).expect_err("property");
        assert!(matches!(err, RepairError::Ambiguous(_)), "{err:?}");

        let text = json!({"type": "integer", "minimum": "0"});
        let repaired = normalize(&json!("-1"), &text).expect("string bound");
        assert_eq!(repaired.value, -1);
    }

    #[test]
    fn property_bound_error_names_the_key() {
        let schema = json!({
            "properties": {
                "age": {"type": "integer", "maximum": 120},
                "score": {"type": "integer", "maximum": 10}
            }
        });
        let err = normalize(&json!({"age": "200", "score": "3"}), &schema).expect_err("age");
        assert!(err.to_string().contains("/age"), "{err}");
        let err = normalize(&json!({"age": "20", "score": "30"}), &schema).expect_err("score");
        let text = err.to_string();
        assert!(text.contains("/score"), "{err}");
        assert!(!text.contains("/age"), "{err}");

        let root = json!({"type": "integer", "maximum": 10});
        let err = normalize(&json!("50"), &root).expect_err("root");
        let text = err.to_string();
        assert!(
            text.contains("coerced value is outside the schema bounds"),
            "{err}"
        );
        assert!(!text.contains('\''), "{err}");
    }

    #[test]
    fn array_bound_error_names_the_index() {
        let schema = json!({
            "type": "array",
            "items": {"type": "integer", "maximum": 10}
        });
        let err = normalize(&json!(["1", "50"]), &schema).expect_err("second");
        assert!(matches!(err, RepairError::Ambiguous(_)), "{err:?}");
        let text = err.to_string();
        assert!(text.contains("[1]"), "{err}");
        assert!(!text.contains("[0]"), "{err}");

        let err = normalize(&json!(["50"]), &schema).expect_err("first");
        assert!(err.to_string().contains("[0]"), "{err}");

        let repaired = normalize(&json!(["5"]), &schema).expect("in range");
        assert_eq!(repaired.value, json!([5]));

        let root = json!({"type": "integer", "maximum": 10});
        let err = normalize(&json!("50"), &root).expect_err("root");
        let text = err.to_string();
        assert!(
            text.contains("coerced value is outside the schema bounds"),
            "{err}"
        );
        assert!(!text.starts_with('['), "{err}");

        let tuple = json!({
            "prefixItems": [
                {"type": "integer", "maximum": 10},
                {"type": "integer", "maximum": 10}
            ]
        });
        let err = normalize(&json!(["1", "50"]), &tuple).expect_err("tuple");
        let text = err.to_string();
        assert!(text.contains("[1]"), "{err}");
        assert!(!text.contains("[0]"), "{err}");
    }

    #[test]
    fn not_rejects_a_coercion_that_matches_the_excluded_schema() {
        let schema = json!({"type": "integer", "not": {"const": 1}});
        let err = normalize(&json!("1"), &schema).expect_err("excluded");
        assert!(matches!(err, RepairError::Ambiguous(_)), "{err:?}");
        let repaired = normalize(&json!("2"), &schema).expect("allowed");
        assert_eq!(repaired.value, 2);
        let kept = normalize(&json!(1), &schema).expect("already");
        assert_eq!(kept.value, 1);
        assert!(kept.rewrites.is_empty());

        let outside = json!({"type": "integer", "not": {"maximum": 0}});
        let repaired = normalize(&json!("1"), &outside).expect("outside the excluded maximum");
        assert_eq!(repaired.value, 1);

        let object = json!({
            "properties": {"n": {"type": "integer"}},
            "not": {"properties": {"n": {"const": 1}}}
        });
        let err = normalize(&json!({"n": "1"}), &object).expect_err("property");
        assert!(matches!(err, RepairError::Ambiguous(_)), "{err:?}");
        let repaired = normalize(&json!({"n": "2"}), &object).expect("other");
        assert_eq!(repaired.value["n"], 2);

        let branch = json!({
            "if": {"const": 1},
            "then": {"enum": [1]},
            "not": {"const": 1}
        });
        let err = normalize(&json!("1"), &branch).expect_err("then");
        assert!(matches!(err, RepairError::Ambiguous(_)), "{err:?}");
        let kept = normalize(&json!("2"), &branch).expect("miss");
        assert_eq!(kept.value, "2");
        assert!(kept.rewrites.is_empty());
    }

    #[test]
    fn applicator_accepts_only_when_properties_and_required_hold() {
        let schema = json!({
            "if": {
                "properties": {"flag": {"const": true}},
                "required": ["flag"]
            },
            "then": {"properties": {"n": {"type": "integer"}}},
            "else": {"properties": {"n": {"type": "string"}}}
        });
        let repaired = normalize(&json!({"flag": true, "n": "1"}), &schema).expect("then");
        assert_eq!(repaired.value["n"], 1);
        assert_eq!(repaired.value["flag"], true);

        let kept = normalize(&json!({"flag": false, "n": "1"}), &schema).expect("wrong flag");
        assert_eq!(kept.value["n"], "1");
        assert!(kept.rewrites.is_empty());

        let kept = normalize(&json!({"n": "1"}), &schema).expect("missing flag");
        assert_eq!(kept.value["n"], "1");
        assert!(kept.rewrites.is_empty());

        let clash = json!({
            "allOf": [
                {"properties": {"n": {"type": "integer"}}},
                {"properties": {"n": {"type": "boolean"}}}
            ]
        });
        let err = normalize(&json!({"n": "1"}), &clash).expect_err("allof");
        assert!(
            err.to_string().contains("does not match the schema type"),
            "{err}"
        );

        let branches = json!({
            "oneOf": [
                {"properties": {"n": {"type": "integer"}}, "required": ["n"]},
                {"properties": {"s": {"type": "string"}}, "required": ["s"]}
            ]
        });
        let repaired = normalize(&json!({"n": "2"}), &branches).expect("one branch");
        assert_eq!(repaired.value["n"], 2);
        let kept = normalize(&json!({"n": "2", "s": "a"}), &branches).expect("two branches");
        assert_eq!(kept.value["n"], "2");
        assert_eq!(kept.value["s"], "a");
        assert!(kept.rewrites.is_empty());

        let rows = json!({
            "if": {"prefixItems": [{"const": "count"}]},
            "then": {"prefixItems": [{}, {"type": "integer"}]},
            "else": {"prefixItems": [{}, {"type": "string"}]}
        });
        let repaired = normalize(&json!(["count", "1"]), &rows).expect("count");
        assert_eq!(repaired.value[1], 1);
        let kept = normalize(&json!(["other", "1"]), &rows).expect("other");
        assert_eq!(kept.value[1], "1");
        assert!(kept.rewrites.is_empty());

        let numbers = json!({
            "if": {"items": {"const": 1}},
            "else": {"items": {"type": "integer"}}
        });
        let repaired = normalize(&json!(["2"]), &numbers).expect("else integer");
        assert_eq!(repaired.value[0], 2);
        let kept = normalize(&json!([1]), &numbers).expect("already");
        assert_eq!(kept.value[0], 1);
        assert!(kept.rewrites.is_empty());
    }

    #[test]
    fn if_then_else_follows_the_matching_branch() {
        let schema = json!({
            "if": {"type": "boolean"},
            "then": {"enum": [true]},
            "else": {"type": "integer"}
        });
        let repaired = normalize(&json!("true"), &schema).expect("then");
        assert_eq!(repaired.value, true);
        // "1" is a boolean string, so the boolean `if` matches.
        let repaired = normalize(&json!("1"), &schema).expect("boolean one");
        assert_eq!(repaired.value, true);
        let repaired = normalize(&json!("2"), &schema).expect("else");
        assert_eq!(repaired.value, 2);
        let kept = normalize(&json!("hello"), &schema).expect("neither");
        assert_eq!(kept.value, "hello");
        assert!(kept.rewrites.is_empty());

        let only_if = json!({
            "if": {"const": 1},
            "else": {"type": "boolean"}
        });
        let repaired = normalize(&json!("1"), &only_if).expect("if const");
        assert_eq!(repaired.value, 1);
        let repaired = normalize(&json!("TRUE"), &only_if).expect("else bool");
        assert_eq!(repaired.value, true);

        let clash = json!({
            "if": {"type": "string"},
            "then": {"type": "integer"}
        });
        let kept = normalize(&json!("1"), &clash).expect("clash");
        assert_eq!(kept.value, "1");
        assert!(kept.rewrites.is_empty());

        let already = normalize(&json!(true), &schema).expect("already");
        assert_eq!(already.value, true);
        assert!(already.rewrites.is_empty());
    }

    #[test]
    fn if_all_of_miss_does_not_apply_then() {
        let schema = json!({
            "if": {"allOf": [{"type": "integer"}, {"type": "integer"}]},
            "then": {
                "type": "object",
                "additionalProperties": false,
                "properties": {"a": {"type": "null"}}
            },
            "else": {
                "type": "object",
                "additionalProperties": false,
                "properties": {"b": {"type": "integer"}}
            }
        });
        let value = json!({"a": null, "b": null});
        let repaired = normalize(&value, &schema).expect("if miss");
        assert_eq!(repaired.value, value);
        assert!(repaired.rewrites.is_empty());
    }

    #[test]
    fn string_keywords_are_not_skipped_by_coercion() {
        let long = json!({"type": "integer", "minLength": 5});
        let err = normalize(&json!("1"), &long).expect_err("short");
        assert!(matches!(err, RepairError::Ambiguous(_)), "{err:?}");
        let repaired =
            normalize(&json!("1"), &json!({"type": "integer", "minLength": 1})).expect("fits");
        assert_eq!(repaired.value, 1);
        let already = normalize(&json!(1), &long).expect("already");
        assert_eq!(already.value, 1);
        assert!(already.rewrites.is_empty());

        let patterned = json!({
            "if": {"pattern": "^yes"},
            "then": {"type": "integer"},
            "else": {"type": "boolean"}
        });
        let kept = normalize(&json!("1"), &patterned).expect("pattern if");
        assert_eq!(kept.value, "1");
        assert!(kept.rewrites.is_empty());

        let one = json!({
            "oneOf": [
                {"type": "integer", "pattern": "^yes"},
                {"type": "boolean"}
            ]
        });
        let kept = normalize(&json!("1"), &one).expect("pattern oneOf");
        assert_eq!(kept.value, "1");
        assert!(kept.rewrites.is_empty());

        let rival = json!({
            "oneOf": [
                {"type": "string", "pattern": "^yes"},
                {"type": "integer"}
            ]
        });
        let kept = normalize(&json!("1"), &rival).expect("rival");
        assert_eq!(kept.value, 1);

        let repaired = normalize(&json!("1"), &json!({"type": "integer", "format": "date"}))
            .expect("format does not block");
        assert_eq!(repaired.value, 1);
    }

    #[test]
    fn content_keywords_are_not_skipped_by_coercion() {
        let encoding = json!({"type": "integer", "contentEncoding": "base64"});
        let repaired = normalize(&json!("1"), &encoding).expect("encoding");
        assert_eq!(repaired.value, 1);

        let media = json!({"type": "integer", "contentMediaType": "text/plain"});
        let repaired = normalize(&json!("1"), &media).expect("media");
        assert_eq!(repaired.value, 1);

        let nested = json!({
            "type": "integer",
            "not": {"contentSchema": {"type": "object"}}
        });
        let err = normalize(&json!("1"), &nested).expect_err("nested");
        assert!(matches!(err, RepairError::Ambiguous(_)), "{err:?}");

        let already = normalize(&json!(1), &encoding).expect("already");
        assert_eq!(already.value, 1);
        assert!(already.rewrites.is_empty());
    }

    #[test]
    fn all_of_applies_every_branch_when_they_agree() {
        let schema = json!({
            "allOf": [{"type": "integer"}, {"enum": [1, 2]}]
        });
        let repaired = normalize(&json!("1"), &schema).expect("agree");
        assert_eq!(repaired.value, 1);

        let conflict = json!({
            "allOf": [{"type": "integer"}, {"type": "boolean"}]
        });
        let err = normalize(&json!("1"), &conflict).expect_err("conflict");
        assert!(
            err.to_string().contains("does not match the schema type"),
            "{err}"
        );

        let text = json!({
            "allOf": [{"type": "string"}, {"type": "integer"}]
        });
        let err = normalize(&json!("1"), &text).expect_err("string and integer");
        assert!(
            err.to_string().contains("does not match the schema type"),
            "{err}"
        );
        let kept = normalize(&json!("hello"), &text).expect("not an integer");
        assert_eq!(kept.value, "hello");
        assert!(kept.rewrites.is_empty());

        let fields = json!({
            "allOf": [
                {"type": "object", "properties": {"n": {"type": "integer"}}},
                {"type": "object", "properties": {"flag": {"type": "boolean"}}}
            ]
        });
        let repaired = normalize(&json!({"n": "1", "flag": "true"}), &fields).expect("fields");
        assert_eq!(repaired.value["n"], 1);
        assert_eq!(repaired.value["flag"], true);

        let already = normalize(&json!(1), &schema).expect("already");
        assert_eq!(already.value, 1);
        assert!(already.rewrites.is_empty());
    }

    #[test]
    fn one_of_coerces_when_only_one_branch_accepts() {
        let schema = json!({
            "oneOf": [{"type": "integer"}, {"type": "boolean"}]
        });
        let repaired = normalize(&json!("2"), &schema).expect("integer");
        assert_eq!(repaired.value, 2);
        // "1" matches both the integer and the boolean branch.
        let kept = normalize(&json!("1"), &schema).expect("both one and true");
        assert_eq!(kept.value, "1");
        assert!(kept.rewrites.is_empty(), "{:?}", kept.rewrites);
        let repaired = normalize(&json!("true"), &schema).expect("bool");
        assert_eq!(repaired.value, true);
        let kept = normalize(&json!("hello"), &schema).expect("neither");
        assert_eq!(kept.value, "hello");
        assert!(kept.rewrites.is_empty());

        let either = json!({
            "oneOf": [{"type": "integer"}, {"type": "string"}]
        });
        let kept = normalize(&json!("1"), &either).expect("both");
        assert_eq!(kept.value, "1");
        assert!(kept.rewrites.is_empty());

        let consts = json!({
            "oneOf": [{"const": 1}, {"const": 2}]
        });
        let repaired = normalize(&json!("1"), &consts).expect("const");
        assert_eq!(repaired.value, 1);

        let any = json!({
            "anyOf": [{"type": "integer"}, {"type": "boolean"}]
        });
        let repaired = normalize(&json!("2"), &any).expect("any integer");
        assert_eq!(repaired.value, 2);
        // "1" matches both branches, so anyOf does not pick one.
        let kept = normalize(&json!("1"), &any).expect("any both");
        assert_eq!(kept.value, "1");
        assert!(kept.rewrites.is_empty(), "{:?}", kept.rewrites);

        let duplicate = json!({
            "oneOf": [{"type": "integer"}, {"type": "integer"}]
        });
        let kept = normalize(&json!("1"), &duplicate).expect("duplicate");
        assert_eq!(kept.value, "1");
        assert!(kept.rewrites.is_empty());

        let nested = json!({
            "type": "object",
            "properties": {
                "n": {"oneOf": [{"type": "integer"}, {"type": "boolean"}]}
            }
        });
        let repaired = normalize(&json!({"n": "2"}), &nested).expect("nested");
        assert_eq!(repaired.value["n"], 2);

        let already = normalize(&json!(1), &schema).expect("already");
        assert_eq!(already.value, 1);
        assert!(already.rewrites.is_empty());
    }

    #[test]
    fn applicator_branch_error_is_not_ok() {
        let all = json!({
            "allOf": [{"type": "integer", "maximum": 10}]
        });
        let err = normalize(&json!("50"), &all).expect_err("allOf");
        assert!(matches!(err, RepairError::Ambiguous(_)), "{err:?}");
        let repaired = normalize(&json!("5"), &all).expect("allOf inside");
        assert_eq!(repaired.value, 5);

        let branch = json!({
            "if": {"type": "integer"},
            "then": {"type": "integer", "maximum": 10}
        });
        let err = normalize(&json!("50"), &branch).expect_err("then");
        assert!(matches!(err, RepairError::Ambiguous(_)), "{err:?}");
        let repaired = normalize(&json!("5"), &branch).expect("then inside");
        assert_eq!(repaired.value, 5);

        let one = json!({
            "oneOf": [{"type": "integer", "maximum": 10}]
        });
        let err = normalize(&json!("50"), &one).expect_err("oneOf");
        assert!(matches!(err, RepairError::Ambiguous(_)), "{err:?}");
        let repaired = normalize(&json!("5"), &one).expect("oneOf inside");
        assert_eq!(repaired.value, 5);
    }

    #[test]
    fn not_honors_a_checkable_schema_that_has_no_type() {
        let not_max = json!({"type": "integer", "not": {"maximum": 10}});
        let err = normalize(&json!("5"), &not_max).expect_err("inside maximum");
        assert!(err.to_string().contains("excluded by not"), "{err}");
        let repaired = normalize(&json!("11"), &not_max).expect("outside maximum");
        assert_eq!(repaired.value, 11);

        let not_min = json!({"type": "integer", "not": {"minimum": 1}});
        let err = normalize(&json!("5"), &not_min).expect_err("inside minimum");
        assert!(err.to_string().contains("excluded by not"), "{err}");
        let repaired = normalize(&json!("0"), &not_min).expect("below minimum");
        assert_eq!(repaired.value, 0);

        let exclusive = json!({"type": "integer", "not": {"exclusiveMaximum": 10}});
        let err = normalize(&json!("9"), &exclusive).expect_err("below exclusive max");
        assert!(err.to_string().contains("excluded by not"), "{err}");
        let repaired = normalize(&json!("10"), &exclusive).expect("at exclusive max");
        assert_eq!(repaired.value, 10);

        let unread = json!({"type": "integer", "not": {"maximum": "10"}});
        let repaired = normalize(&json!("5"), &unread).expect("non-numeric bound");
        assert_eq!(repaired.value, 5);

        let multiple = json!({"type": "integer", "not": {"multipleOf": 2}});
        let err = normalize(&json!("4"), &multiple).expect_err("multiple");
        assert!(err.to_string().contains("excluded by not"), "{err}");
        let repaired = normalize(&json!("3"), &multiple).expect("not a multiple");
        assert_eq!(repaired.value, 3);

        let size = json!({
            "items": {"type": "integer"},
            "not": {"minItems": 1}
        });
        let err = normalize(&json!(["1"]), &size).expect_err("minItems");
        assert!(err.to_string().contains("excluded by not"), "{err}");
        let repaired = normalize(&json!([]), &size).expect("empty");
        assert_eq!(repaired.value, json!([]));

        let unique = json!({
            "items": {"type": "integer"},
            "not": {"uniqueItems": true}
        });
        let err = normalize(&json!(["1", "2"]), &unique).expect_err("unique");
        assert!(err.to_string().contains("excluded by not"), "{err}");
        let repaired = normalize(&json!(["1", "1"]), &unique).expect("duplicates");
        assert_eq!(repaired.value, json!([1, 1]));

        let contained = json!({
            "items": {"type": "integer"},
            "not": {"contains": {"const": 1}}
        });
        let err = normalize(&json!(["1"]), &contained).expect_err("contains");
        assert!(err.to_string().contains("excluded by not"), "{err}");
        let repaired = normalize(&json!(["2"]), &contained).expect("other item");
        assert_eq!(repaired.value, json!([2]));
    }

    #[test]
    fn split_all_of_rejects_a_coercion_a_later_branch_excludes() {
        let all_of = json!({
            "allOf": [{"type": "integer"}, {"maximum": 10}]
        });
        let err = normalize(&json!("11"), &all_of).expect_err("split");
        assert!(
            err.to_string().contains("outside the schema bounds"),
            "{err}"
        );
        let repaired = normalize(&json!("5"), &all_of).expect("inside");
        assert_eq!(repaired.value, 5);
        let kept = normalize(&json!("hello"), &all_of).expect("not a number");
        assert_eq!(kept.value, "hello");
        assert!(kept.rewrites.is_empty());
        let already = normalize(&json!(11), &all_of).expect("already a number");
        assert_eq!(already.value, 11);
        assert!(already.rewrites.is_empty());
    }

    #[test]
    fn branch_bound_rejects_a_later_property_coercion() {
        let schema = json!({
            "type": "object",
            "properties": {"n": {"type": "integer"}},
            "if": {
                "properties": {"flag": {"const": true}},
                "required": ["flag"]
            },
            "then": {"properties": {"n": {"maximum": 10}}},
            "else": {"properties": {"n": {"maximum": 3}}}
        });
        let err = normalize(&json!({"flag": false, "n": "9"}), &schema).expect_err("else");
        let text = err.to_string();
        assert!(text.contains("'n'"), "{err}");
        assert!(text.contains("outside the schema bounds"), "{err}");
        let repaired = normalize(&json!({"flag": false, "n": "2"}), &schema).expect("inside else");
        assert_eq!(repaired.value["n"], 2);
        assert_eq!(repaired.value["flag"], false);

        let err = normalize(&json!({"flag": true, "n": "11"}), &schema).expect_err("then");
        let text = err.to_string();
        assert!(text.contains("'n'"), "{err}");
        assert!(text.contains("outside the schema bounds"), "{err}");
        let repaired = normalize(&json!({"flag": true, "n": "4"}), &schema).expect("inside then");
        assert_eq!(repaired.value["n"], 4);

        let overlay = json!({
            "properties": {"n": {"type": "integer"}},
            "allOf": [{"properties": {"n": {"maximum": 3}}}]
        });
        let err = normalize(&json!({"n": "9"}), &overlay).expect_err("allOf property");
        assert!(err.to_string().contains("'n'"), "{err}");
        let repaired = normalize(&json!({"n": "2"}), &overlay).expect("allOf inside");
        assert_eq!(repaired.value["n"], 2);

        let rows = json!({
            "items": {"type": "integer"},
            "allOf": [{"items": {"maximum": 3}}]
        });
        let err = normalize(&json!(["9"]), &rows).expect_err("item bound");
        let text = err.to_string();
        assert!(text.contains("[0]"), "{err}");
        assert!(text.contains("outside the schema bounds"), "{err}");
        let repaired = normalize(&json!(["2"]), &rows).expect("item inside");
        assert_eq!(repaired.value, json!([2]));

        let tuple = json!({
            "prefixItems": [{"type": "integer"}],
            "allOf": [{"prefixItems": [{"maximum": 3}]}]
        });
        let err = normalize(&json!(["9"]), &tuple).expect_err("prefix bound");
        assert!(err.to_string().contains("[0]"), "{err}");
        let repaired = normalize(&json!(["2"]), &tuple).expect("prefix inside");
        assert_eq!(repaired.value, json!([2]));

        let draft4 = json!({
            "items": [{"type": "integer"}],
            "allOf": [{"items": [{"maximum": 3}]}]
        });
        let err = normalize(&json!(["9"]), &draft4).expect_err("draft4 tuple");
        assert!(err.to_string().contains("[0]"), "{err}");
        let repaired = normalize(&json!(["2"]), &draft4).expect("draft4 inside");
        assert_eq!(repaired.value, json!([2]));
    }

    #[test]
    fn split_branch_rechecks_a_coercion_the_outer_type_produced() {
        let ranges = json!({
            "type": "integer",
            "anyOf": [{"maximum": 3}, {"minimum": 10}]
        });
        let err = normalize(&json!("9"), &ranges).expect_err("anyOf neither");
        assert!(
            err.to_string().contains("outside the schema bounds"),
            "{err}"
        );
        let repaired = normalize(&json!("2"), &ranges).expect("anyOf low");
        assert_eq!(repaired.value, 2);
        let repaired = normalize(&json!("11"), &ranges).expect("anyOf high");
        assert_eq!(repaired.value, 11);
        let already = normalize(&json!(9), &ranges).expect("already outside");
        assert_eq!(already.value, 9);
        assert!(already.rewrites.is_empty());
        let kept = normalize(&json!("hello"), &ranges).expect("not a number");
        assert_eq!(kept.value, "hello");
        assert!(kept.rewrites.is_empty());

        let neither = json!({
            "type": "integer",
            "oneOf": [{"maximum": 3}, {"minimum": 10}]
        });
        let err = normalize(&json!("9"), &neither).expect_err("oneOf neither");
        assert!(
            err.to_string().contains("outside the schema bounds"),
            "{err}"
        );
        let repaired = normalize(&json!("2"), &neither).expect("oneOf low");
        assert_eq!(repaired.value, 2);

        let both = json!({
            "type": "integer",
            "oneOf": [{"minimum": 0}, {"maximum": 100}]
        });
        let err = normalize(&json!("5"), &both).expect_err("oneOf both");
        assert!(
            err.to_string()
                .contains("matches more than one schema branch"),
            "{err}"
        );
        let repaired = normalize(&json!("101"), &both).expect("oneOf only minimum");
        assert_eq!(repaired.value, 101);
        let kept = normalize(&json!("hello"), &both).expect("oneOf text");
        assert_eq!(kept.value, "hello");
        assert!(kept.rewrites.is_empty());

        let empty_one = json!({"type": "integer", "oneOf": []});
        let err = normalize(&json!("1"), &empty_one).expect_err("empty oneOf");
        assert!(matches!(err, RepairError::Ambiguous(_)), "{err}");
        let empty_any = json!({"type": "integer", "anyOf": []});
        let err = normalize(&json!("1"), &empty_any).expect_err("empty anyOf");
        assert!(matches!(err, RepairError::Ambiguous(_)), "{err}");

        let property = json!({
            "type": "object",
            "properties": {"n": {"type": "integer"}},
            "oneOf": [{"properties": {"n": {"maximum": 3}}}]
        });
        let err = normalize(&json!({"n": "9"}), &property).expect_err("property oneOf");
        let text = err.to_string();
        assert!(text.contains("'n'"), "{err}");
        assert!(text.contains("outside the schema bounds"), "{err}");
        let repaired = normalize(&json!({"n": "2"}), &property).expect("property inside");
        assert_eq!(repaired.value["n"], 2);

        let property_any = json!({
            "type": "object",
            "properties": {
                "n": {
                    "type": "integer",
                    "anyOf": [{"maximum": 3}, {"minimum": 10}]
                }
            }
        });
        let err = normalize(&json!({"n": "9"}), &property_any).expect_err("property anyOf");
        assert_eq!(
            err.to_string(),
            "/n: coerced value is outside the schema bounds"
        );
        let repaired = normalize(&json!({"n": "2"}), &property_any).expect("property anyOf inside");
        assert_eq!(repaired.value["n"], 2);

        let rows = json!({
            "items": {"type": "integer"},
            "oneOf": [{"items": {"maximum": 3}}]
        });
        let err = normalize(&json!(["9"]), &rows).expect_err("item oneOf");
        let text = err.to_string();
        assert!(text.contains("[0]"), "{err}");
        assert!(text.contains("outside the schema bounds"), "{err}");
        let repaired = normalize(&json!(["2"]), &rows).expect("item inside");
        assert_eq!(repaired.value, json!([2]));

        let tuple = json!({
            "prefixItems": [{"type": "integer"}],
            "anyOf": [{"prefixItems": [{"maximum": 3}]}]
        });
        let err = normalize(&json!(["9"]), &tuple).expect_err("prefix anyOf");
        assert!(err.to_string().contains("[0]"), "{err}");
        let repaired = normalize(&json!(["2"]), &tuple).expect("prefix inside");
        assert_eq!(repaired.value, json!([2]));
    }

    #[test]
    fn sibling_if_rechecks_a_coercion_when_another_applicator_is_present() {
        let schema = json!({
            "type": "integer",
            "allOf": [{"type": "integer"}],
            "if": {"minimum": 0},
            "then": {"maximum": 10}
        });
        let err = normalize(&json!("11"), &schema).expect_err("then bound");
        assert!(
            err.to_string().contains("outside the schema bounds"),
            "{err}"
        );
        let repaired = normalize(&json!("5"), &schema).expect("inside then");
        assert_eq!(repaired.value, 5);
        let kept = normalize(&json!("hello"), &schema).expect("not a number");
        assert_eq!(kept.value, "hello");
        assert!(kept.rewrites.is_empty());
        let already = normalize(&json!(11), &schema).expect("already a number");
        assert_eq!(already.value, 11);
        assert!(already.rewrites.is_empty());

        let plain = json!({
            "type": "integer",
            "if": {"minimum": 0},
            "then": {"maximum": 10}
        });
        let err = normalize(&json!("11"), &plain).expect_err("then without allOf");
        assert!(
            err.to_string().contains("outside the schema bounds"),
            "{err}"
        );
        let repaired = normalize(&json!("5"), &plain).expect("plain inside");
        assert_eq!(repaired.value, 5);

        let otherwise = json!({
            "type": "integer",
            "allOf": [{"type": "integer"}],
            "if": {"minimum": 100},
            "else": {"maximum": 10}
        });
        let err = normalize(&json!("11"), &otherwise).expect_err("else bound");
        assert!(
            err.to_string().contains("outside the schema bounds"),
            "{err}"
        );
        let repaired = normalize(&json!("5"), &otherwise).expect("else inside");
        assert_eq!(repaired.value, 5);

        let nested = json!({
            "type": "object",
            "properties": {
                "n": {"type": "integer"},
                "s": {"type": "string"}
            },
            "allOf": [{"type": "object"}],
            "if": {"type": "object"},
            "then": {"properties": {"s": {"type": "integer"}}}
        });
        let err = normalize(&json!({"n": "2", "s": "3"}), &nested).expect_err("then type");
        let text = err.to_string();
        assert!(text.contains("'s'"), "{err}");
        assert!(text.contains("does not match the schema type"), "{err}");
    }

    #[test]
    fn nested_applicator_rechecks_a_coercion_the_outer_type_produced() {
        let ranges = json!({
            "type": "integer",
            "oneOf": [{"oneOf": [{"maximum": 3}, {"minimum": 10}]}]
        });
        let err = normalize(&json!("9"), &ranges).expect_err("nested neither");
        assert!(
            err.to_string().contains("outside the schema bounds"),
            "{err}"
        );
        let repaired = normalize(&json!("2"), &ranges).expect("nested low");
        assert_eq!(repaired.value, 2);
        let repaired = normalize(&json!("11"), &ranges).expect("nested high");
        assert_eq!(repaired.value, 11);
        let already = normalize(&json!(9), &ranges).expect("already outside");
        assert_eq!(already.value, 9);
        assert!(already.rewrites.is_empty());
        let kept = normalize(&json!("hello"), &ranges).expect("not a number");
        assert_eq!(kept.value, "hello");
        assert!(kept.rewrites.is_empty());

        let both = json!({
            "type": "integer",
            "anyOf": [{"oneOf": [{"minimum": 0}, {"maximum": 100}]}]
        });
        let err = normalize(&json!("5"), &both).expect_err("nested both");
        assert!(
            err.to_string()
                .contains("matches more than one schema branch"),
            "{err}"
        );

        let wrapped = json!({
            "type": "integer",
            "if": {"minimum": 0},
            "then": {"oneOf": [{"maximum": 3}]}
        });
        let err = normalize(&json!("9"), &wrapped).expect_err("then oneOf");
        assert!(
            err.to_string().contains("outside the schema bounds"),
            "{err}"
        );
        let repaired = normalize(&json!("2"), &wrapped).expect("then oneOf inside");
        assert_eq!(repaired.value, 2);

        let all = json!({
            "type": "integer",
            "oneOf": [{"allOf": [{"maximum": 3}]}]
        });
        let err = normalize(&json!("9"), &all).expect_err("nested allOf");
        assert!(
            err.to_string().contains("outside the schema bounds"),
            "{err}"
        );
        let repaired = normalize(&json!("2"), &all).expect("nested allOf inside");
        assert_eq!(repaired.value, 2);

        let property = json!({
            "type": "object",
            "properties": {"n": {"type": "integer"}},
            "if": {"type": "object"},
            "then": {
                "properties": {
                    "n": {"anyOf": [{"maximum": 3}, {"minimum": 10}]}
                }
            }
        });
        let err = normalize(&json!({"n": "9"}), &property).expect_err("then property anyOf");
        let text = err.to_string();
        assert!(text.contains("'n'"), "{err}");
        assert!(text.contains("outside the schema bounds"), "{err}");
        let repaired = normalize(&json!({"n": "2"}), &property).expect("then property inside");
        assert_eq!(repaired.value["n"], 2);
    }

    #[test]
    fn nested_string_keyword_is_not_a_branch_miss() {
        let schema = json!({
            "type": "object",
            "properties": {"n": {"type": "integer"}},
            "anyOf": [{"properties": {"s": {"pattern": "^a"}}}]
        });
        let repaired = normalize(&json!({"n": "1", "s": "zzz"}), &schema).expect("nested pattern");
        assert_eq!(repaired.value["n"], 1);
        assert_eq!(repaired.value["s"], "zzz");

        let all_of_pattern = json!({
            "type": "object",
            "properties": {"n": {"type": "integer"}},
            "allOf": [{
                "properties": {
                    "n": {"maximum": 3},
                    "s": {"pattern": "^a"}
                }
            }]
        });
        let repaired = normalize(&json!({"n": "9", "s": "zzz"}), &all_of_pattern)
            .expect("pattern in the same allOf branch skips the bound");
        assert_eq!(repaired.value["n"], 9);
        assert_eq!(repaired.value["s"], "zzz");

        let split_all = json!({
            "type": "object",
            "properties": {"n": {"type": "integer"}},
            "allOf": [
                {"properties": {"n": {"maximum": 3}}},
                {"properties": {"s": {"pattern": "^a"}}}
            ]
        });
        let err = normalize(&json!({"n": "9", "s": "zzz"}), &split_all)
            .expect_err("a sibling allOf bound still rejects");
        let text = err.to_string();
        assert!(text.contains("'n'"), "{err}");
        assert!(text.contains("outside the schema bounds"), "{err}");

        let format_if = json!({
            "type": "object",
            "properties": {"n": {"type": "integer"}},
            "if": {"properties": {"s": {"format": "email"}}},
            "then": {"properties": {"n": {"minimum": 0}}},
            "else": {"properties": {"n": {"maximum": 0}}}
        });
        let repaired = normalize(&json!({"n": "1", "s": "not-an-email"}), &format_if)
            .expect("nested format is not a failed if");
        assert_eq!(repaired.value["n"], 1);
        assert_eq!(repaired.value["s"], "not-an-email");

        let mixed = json!({
            "type": "integer",
            "oneOf": [{"maximum": 3}, {"pattern": "^1"}]
        });
        let repaired = normalize(&json!("2"), &mixed).expect("pattern sibling");
        assert_eq!(repaired.value, 2);
        let repaired = normalize(&json!("9"), &mixed).expect("pattern skips the bound");
        assert_eq!(repaired.value, 9);
    }

    #[test]
    fn conditional_rechecks_the_coerced_value() {
        let string_if = json!({
            "type": "object",
            "properties": {"n": {"type": "integer"}},
            "if": {"properties": {"n": {"type": "string"}}},
            "then": {"properties": {"n": {"maximum": 0}}},
            "else": {"properties": {"n": {"maximum": 100}}}
        });
        let repaired = normalize(&json!({"n": "5"}), &string_if).expect("string if flips to else");
        assert_eq!(repaired.value["n"], 5);

        let const_if = json!({
            "type": "object",
            "properties": {"n": {"type": "integer"}},
            "if": {"properties": {"n": {"const": "5"}}},
            "then": {"properties": {"n": {"maximum": 0}}},
            "else": {"properties": {"n": {"maximum": 100}}}
        });
        let repaired = normalize(&json!({"n": "5"}), &const_if).expect("const if flips to else");
        assert_eq!(repaired.value["n"], 5);

        let items = json!({
            "type": "array",
            "items": {"type": "integer"},
            "if": {"items": {"type": "string"}},
            "then": {"items": {"maximum": 0}},
            "else": {"items": {"maximum": 100}}
        });
        let repaired = normalize(&json!(["5"]), &items).expect("item if flips to else");
        assert_eq!(repaired.value[0], 5);

        let tight_else = json!({
            "type": "object",
            "properties": {"n": {"type": "integer"}},
            "if": {"properties": {"n": {"type": "string"}}},
            "then": {"properties": {"n": {"maximum": 0}}},
            "else": {"properties": {"n": {"maximum": 3}}}
        });
        let err =
            normalize(&json!({"n": "5"}), &tight_else).expect_err("else bound after coercion");
        let text = err.to_string();
        assert!(text.contains("'n'"), "{err}");
        assert!(text.contains("outside the schema bounds"), "{err}");

        // minLength does not apply to the coerced number, so `if` still matches
        // and `then` rejects.
        let length_if = json!({
            "type": "object",
            "properties": {"n": {"type": "integer"}},
            "if": {"properties": {"n": {"minLength": 10}}},
            "then": {"properties": {"n": {"maximum": 0}}},
            "else": {"properties": {"n": {"maximum": 100}}}
        });
        let err = normalize(&json!({"n": "5"}), &length_if).expect_err("length if still matches");
        assert!(
            err.to_string().contains("outside the schema bounds"),
            "{err}"
        );
    }

    #[test]
    fn annotation_values_are_not_string_keywords() {
        let enumerated = json!({
            "type": "integer",
            "anyOf": [{"maximum": 3}, {"enum": [{"format": "json"}]}]
        });
        let err = normalize(&json!("9"), &enumerated).expect_err("enum value is not format");
        assert!(
            err.to_string().contains("outside the schema bounds"),
            "{err}"
        );

        let example = json!({
            "type": "object",
            "properties": {"n": {"type": "integer"}},
            "anyOf": [{
                "example": {"format": "json"},
                "properties": {"n": {"maximum": 3}}
            }]
        });
        let err = normalize(&json!({"n": "9"}), &example).expect_err("example is not format");
        let text = err.to_string();
        assert!(text.contains("'n'"), "{err}");
        assert!(text.contains("outside the schema bounds"), "{err}");

        let constant = json!({
            "type": "object",
            "properties": {"n": {"type": "integer"}},
            "anyOf": [
                {"properties": {"n": {"maximum": 3}}},
                {"const": {"pattern": "a"}}
            ]
        });
        let err = normalize(&json!({"n": "9"}), &constant).expect_err("const is not pattern");
        let text = err.to_string();
        assert!(text.contains("'n'"), "{err}");
        assert!(text.contains("outside the schema bounds"), "{err}");
    }

    #[test]
    fn string_keyword_does_not_hide_a_sibling_applicator() {
        let wrapped = json!({
            "type": "object",
            "properties": {"n": {"type": "integer"}},
            "anyOf": [{
                "allOf": [
                    {"properties": {"n": {"maximum": 3}}},
                    {"properties": {"s": {"pattern": "^a"}}}
                ]
            }]
        });
        let err =
            normalize(&json!({"n": "9", "s": "zzz"}), &wrapped).expect_err("wrapped sibling bound");
        let text = err.to_string();
        assert!(text.contains("'n'"), "{err}");
        assert!(text.contains("outside the schema bounds"), "{err}");

        let same_object = json!({
            "type": "object",
            "properties": {"n": {"type": "integer"}},
            "anyOf": [{
                "properties": {
                    "n": {"maximum": 3},
                    "s": {"pattern": "^a"}
                }
            }]
        });
        let repaired = normalize(&json!({"n": "9", "s": "zzz"}), &same_object)
            .expect("pattern beside the bound stays inconclusive");
        assert_eq!(repaired.value["n"], 9);
        assert_eq!(repaired.value["s"], "zzz");

        let conditional = json!({
            "type": "integer",
            "anyOf": [{
                "if": {"minimum": 0},
                "then": {"maximum": 10},
                "else": {"pattern": "^a"}
            }]
        });
        let err = normalize(&json!("11"), &conditional).expect_err("wrapped then");
        assert!(
            err.to_string().contains("outside the schema bounds"),
            "{err}"
        );
        let repaired = normalize(&json!("5"), &conditional).expect("wrapped then inside");
        assert_eq!(repaired.value, 5);

        let items = json!({
            "type": "array",
            "items": {"type": "integer"},
            "anyOf": [{
                "items": {"allOf": [{"maximum": 3}, {"pattern": "^a"}]}
            }]
        });
        let err = normalize(&json!(["9"]), &items).expect_err("item allOf");
        assert!(
            err.to_string().contains("outside the schema bounds"),
            "{err}"
        );

        let excluded = json!({
            "type": "integer",
            "anyOf": [{
                "allOf": [{"maximum": 3}],
                "not": {"pattern": "^a"}
            }]
        });
        let err = normalize(&json!("9"), &excluded).expect_err("not pattern");
        assert!(
            err.to_string().contains("outside the schema bounds"),
            "{err}"
        );
    }

    #[test]
    fn nested_keywords_recheck_the_coerced_value() {
        let extra = json!({
            "type": "object",
            "additionalProperties": {"type": "integer"},
            "anyOf": [{"additionalProperties": {"maximum": 3}}]
        });
        let err = normalize(&json!({"a": "9"}), &extra).expect_err("additional");
        let text = err.to_string();
        assert!(text.contains("'a'"), "{err}");
        assert!(text.contains("outside the schema bounds"), "{err}");
        let repaired = normalize(&json!({"a": "2"}), &extra).expect("additional inside");
        assert_eq!(repaired.value["a"], 2);
        let already = normalize(&json!({"a": 9}), &extra).expect("already outside");
        assert_eq!(already.value["a"], 9);
        assert!(already.rewrites.is_empty());

        let dependent = json!({
            "type": "object",
            "properties": {"n": {"type": "integer"}},
            "anyOf": [{
                "dependentSchemas": {
                    "flag": {"properties": {"n": {"maximum": 3}}}
                }
            }]
        });
        let err = normalize(&json!({"n": "9", "flag": true}), &dependent).expect_err("dependent");
        let text = err.to_string();
        assert!(text.contains("'n'"), "{err}");
        assert!(text.contains("outside the schema bounds"), "{err}");
        let repaired = normalize(&json!({"n": "9"}), &dependent).expect("flag absent");
        assert_eq!(repaired.value["n"], 9);

        let dependencies = json!({
            "type": "object",
            "properties": {"n": {"type": "integer"}},
            "anyOf": [{
                "dependencies": {
                    "flag": {"properties": {"n": {"maximum": 3}}}
                }
            }]
        });
        let err =
            normalize(&json!({"n": "9", "flag": true}), &dependencies).expect_err("dependencies");
        assert!(
            err.to_string().contains("outside the schema bounds"),
            "{err}"
        );

        let contained = json!({
            "type": "array",
            "items": {"type": "integer"},
            "anyOf": [{
                "contains": {"anyOf": [{"maximum": 3}, {"minimum": 10}]},
                "minContains": 1
            }]
        });
        let err = normalize(&json!(["9"]), &contained).expect_err("contains");
        assert!(err.to_string().contains("misses contains"), "{err}");
        let repaired = normalize(&json!(["2"]), &contained).expect("contains inside");
        assert_eq!(repaired.value[0], 2);

        let reference = json!({
            "type": "integer",
            "oneOf": [{"maximum": 3}, {"$ref": "#/$defs/other"}]
        });
        let repaired = normalize(&json!("2"), &reference).expect("ref is not a second match");
        assert_eq!(repaired.value, 2);
        let repaired = normalize(&json!("9"), &reference).expect("ref does not prove a miss");
        assert_eq!(repaired.value, 9);

        let dynamic = json!({
            "type": "integer",
            "if": {"$dynamicRef": "#positive"},
            "then": {"maximum": 0},
            "else": {"maximum": 100}
        });
        let repaired = normalize(&json!("5"), &dynamic).expect("dynamic ref does not select then");
        assert_eq!(repaired.value, 5);

        let flipped = json!({
            "type": "object",
            "properties": {"n": {"type": "integer"}},
            "if": {"properties": {"n": {"type": "string"}}},
            "then": {"properties": {"m": {"type": "integer", "maximum": 0}}},
            "else": {"properties": {"n": {"maximum": 100}}}
        });
        let repaired =
            normalize(&json!({"n": "5", "m": "9"}), &flipped).expect("then was chosen early");
        assert_eq!(repaired.value["n"], 5);
        assert_eq!(repaired.value["m"], "9");
    }

    #[test]
    fn root_contains_and_dependent_schemas_recheck_a_coercion() {
        let contained = json!({
            "type": "array",
            "items": {"type": "integer"},
            "contains": {"anyOf": [{"maximum": 3}, {"minimum": 10}]},
            "minContains": 1
        });
        let err = normalize(&json!(["9"]), &contained).expect_err("root contains");
        assert!(err.to_string().contains("misses contains"), "{err}");
        let repaired = normalize(&json!(["2"]), &contained).expect("root contains inside");
        assert_eq!(repaired.value[0], 2);
        let already = normalize(&json!([9]), &contained).expect("already outside contains");
        assert_eq!(already.value[0], 9);
        assert!(already.rewrites.is_empty());

        let dependent = json!({
            "type": "object",
            "properties": {"n": {"type": "integer"}},
            "dependentSchemas": {
                "flag": {
                    "anyOf": [
                        {"properties": {"n": {"maximum": 3}}},
                        {"properties": {"n": {"minimum": 10}}}
                    ]
                }
            }
        });
        let err =
            normalize(&json!({"n": "9", "flag": true}), &dependent).expect_err("root dependent");
        let text = err.to_string();
        assert!(text.contains("'n'"), "{err}");
        assert!(text.contains("outside the schema bounds"), "{err}");
        let repaired =
            normalize(&json!({"n": "2", "flag": true}), &dependent).expect("dependent inside");
        assert_eq!(repaired.value["n"], 2);
        let absent = normalize(&json!({"n": "9"}), &dependent).expect("flag absent");
        assert_eq!(absent.value["n"], 9);
        let already = normalize(&json!({"n": 9, "flag": true}), &dependent)
            .expect("already outside dependent");
        assert_eq!(already.value["n"], 9);
        assert!(already.rewrites.is_empty());

        let direct = json!({
            "type": "object",
            "properties": {"n": {"type": "integer"}},
            "dependentSchemas": {
                "flag": {"properties": {"n": {"maximum": 3}}}
            }
        });
        let err = normalize(&json!({"n": "9", "flag": true}), &direct)
            .expect_err("direct dependent bound");
        let text = err.to_string();
        assert!(text.contains("'n'"), "{err}");
        assert!(text.contains("outside the schema bounds"), "{err}");
        let repaired = normalize(&json!({"n": "2", "flag": true}), &direct).expect("direct inside");
        assert_eq!(repaired.value["n"], 2);

        let dependencies = json!({
            "type": "object",
            "properties": {"n": {"type": "integer"}},
            "dependencies": {
                "flag": {
                    "anyOf": [
                        {"properties": {"n": {"maximum": 3}}},
                        {"properties": {"n": {"minimum": 10}}}
                    ]
                }
            }
        });
        let err = normalize(&json!({"n": "9", "flag": true}), &dependencies)
            .expect_err("root dependencies");
        assert!(
            err.to_string().contains("outside the schema bounds"),
            "{err}"
        );

        let mixed = json!({
            "type": "object",
            "properties": {
                "n": {"type": "integer"},
                "m": {"type": "integer"}
            }
        });
        let repaired =
            normalize(&json!({"n": "5", "m": "hello"}), &mixed).expect("uncoercible sibling");
        assert_eq!(repaired.value["n"], 5);
        assert_eq!(repaired.value["m"], "hello");
    }

    #[test]
    fn inconclusive_applicator_does_not_hide_a_later_bound() {
        let contained = json!({
            "type": "array",
            "items": {"type": "integer"},
            "anyOf": [{
                "allOf": [{"pattern": "^a"}],
                "contains": {"anyOf": [{"maximum": 3}, {"minimum": 10}]},
                "minContains": 1
            }]
        });
        let err = normalize(&json!(["9"]), &contained).expect_err("wrapped contains");
        assert!(err.to_string().contains("misses contains"), "{err}");
        let repaired = normalize(&json!(["2"]), &contained).expect("wrapped contains inside");
        assert_eq!(repaired.value[0], 2);

        let property = json!({
            "type": "object",
            "properties": {"n": {"type": "integer"}},
            "anyOf": [{
                "allOf": [{"pattern": "^a"}],
                "properties": {"n": {"anyOf": [{"maximum": 3}, {"minimum": 10}]}}
            }]
        });
        let err = normalize(&json!({"n": "9"}), &property).expect_err("wrapped property");
        let text = err.to_string();
        assert!(text.contains("'n'"), "{err}");
        assert!(text.contains("outside the schema bounds"), "{err}");
        let repaired = normalize(&json!({"n": "2"}), &property).expect("wrapped property inside");
        assert_eq!(repaired.value["n"], 2);

        let extra = json!({
            "type": "object",
            "additionalProperties": {"type": "integer"},
            "anyOf": [{
                "allOf": [{"pattern": "^a"}],
                "additionalProperties": {"anyOf": [{"maximum": 3}, {"minimum": 10}]}
            }]
        });
        let err = normalize(&json!({"a": "9"}), &extra).expect_err("wrapped additional");
        let text = err.to_string();
        assert!(text.contains("'a'"), "{err}");
        assert!(text.contains("outside the schema bounds"), "{err}");
        let repaired = normalize(&json!({"a": "2"}), &extra).expect("wrapped additional inside");
        assert_eq!(repaired.value["a"], 2);

        let dependent = json!({
            "type": "object",
            "properties": {"n": {"type": "integer"}},
            "anyOf": [{
                "allOf": [{"pattern": "^a"}],
                "dependentSchemas": {
                    "flag": {
                        "anyOf": [
                            {"properties": {"n": {"maximum": 3}}},
                            {"properties": {"n": {"minimum": 10}}}
                        ]
                    }
                }
            }]
        });
        let err =
            normalize(&json!({"n": "9", "flag": true}), &dependent).expect_err("wrapped dependent");
        let text = err.to_string();
        assert!(text.contains("'n'"), "{err}");
        assert!(text.contains("outside the schema bounds"), "{err}");
        let repaired = normalize(&json!({"n": "2", "flag": true}), &dependent)
            .expect("wrapped dependent inside");
        assert_eq!(repaired.value["n"], 2);
        let absent = normalize(&json!({"n": "9"}), &dependent).expect("flag absent");
        assert_eq!(absent.value["n"], 9);

        let dependencies = json!({
            "type": "object",
            "properties": {"n": {"type": "integer"}},
            "anyOf": [{
                "allOf": [{"pattern": "^a"}],
                "dependencies": {
                    "flag": {
                        "anyOf": [
                            {"properties": {"n": {"maximum": 3}}},
                            {"properties": {"n": {"minimum": 10}}}
                        ]
                    }
                }
            }]
        });
        let err = normalize(&json!({"n": "9", "flag": true}), &dependencies)
            .expect_err("wrapped dependencies");
        assert!(
            err.to_string().contains("outside the schema bounds"),
            "{err}"
        );

        let items = json!({
            "type": "array",
            "items": {"type": "integer"},
            "anyOf": [{
                "allOf": [{"pattern": "^a"}],
                "items": {"anyOf": [{"maximum": 3}, {"minimum": 10}]}
            }]
        });
        let err = normalize(&json!(["9"]), &items).expect_err("wrapped items");
        let text = err.to_string();
        assert!(text.contains("[0]"), "{err}");
        assert!(text.contains("outside the schema bounds"), "{err}");
        let repaired = normalize(&json!(["2"]), &items).expect("wrapped items inside");
        assert_eq!(repaired.value[0], 2);

        let hidden_by_contains = json!({
            "type": "array",
            "items": {"type": "integer"},
            "anyOf": [{
                "contains": {"anyOf": [{"minimum": 100}, {"pattern": "^a"}]},
                "items": {"anyOf": [{"maximum": 3}, {"minimum": 10}]}
            }]
        });
        let err = normalize(&json!(["9"]), &hidden_by_contains).expect_err("contains hides items");
        let text = err.to_string();
        assert!(text.contains("[0]"), "{err}");
        assert!(text.contains("outside the schema bounds"), "{err}");
        let repaired =
            normalize(&json!(["2"]), &hidden_by_contains).expect("contains does not reject a hit");
        assert_eq!(repaired.value[0], 2);
    }

    #[test]
    fn contains_count_keeps_a_limit_an_unevaluable_item_cannot_break() {
        let both = json!({
            "type": "array",
            "items": {"type": "integer"},
            "oneOf": [
                {"minItems": 1},
                {
                    "contains": {"anyOf": [{"maximum": 3}, {"pattern": "^a"}]},
                    "minContains": 1,
                    "maxContains": 5
                }
            ]
        });
        let err = normalize(&json!(["2", "9"]), &both).expect_err("two branches");
        assert!(
            err.to_string()
                .contains("matches more than one schema branch"),
            "{err}"
        );
        let kept = normalize(&json!(["9"]), &both).expect("pattern item is not a second match");
        assert_eq!(kept.value[0], 9);
        let err = normalize(&json!(["2"]), &both).expect_err("both conclusive");
        assert!(
            err.to_string()
                .contains("matches more than one schema branch"),
            "{err}"
        );

        let direct = json!({
            "type": "array",
            "items": {"type": "integer"},
            "oneOf": [
                {"minItems": 1},
                {"contains": {"maximum": 3}, "minContains": 1, "maxContains": 5}
            ]
        });
        let err = normalize(&json!(["2", "9"]), &direct).expect_err("direct contains");
        assert!(
            err.to_string()
                .contains("matches more than one schema branch"),
            "{err}"
        );

        let over = json!({
            "type": "array",
            "items": {"type": "integer"},
            "contains": {"anyOf": [{"maximum": 3}, {"pattern": "^a"}]},
            "minContains": 1,
            "maxContains": 1
        });
        let err = normalize(&json!(["2", "1", "9"]), &over).expect_err("over max");
        assert!(err.to_string().contains("outside maxContains"), "{err}");
        let kept = normalize(&json!(["2", "9"]), &over).expect("maybe over max");
        assert_eq!(kept.value[0], 2);
        assert_eq!(kept.value[1], 9);
        let kept = normalize(&json!(["9"]), &over).expect("maybe under min");
        assert_eq!(kept.value[0], 9);

        let bounded = json!({
            "type": "array",
            "items": {"type": "integer"},
            "contains": {"anyOf": [{"maximum": 3}, {"minimum": 10}]},
            "minContains": 1,
            "maxContains": 1
        });
        let repaired = normalize(&json!(["2", "9"]), &bounded).expect("one real hit");
        assert_eq!(repaired.value[0], 2);
        assert_eq!(repaired.value[1], 9);
        let err = normalize(&json!(["2", "1"]), &bounded).expect_err("two real hits");
        assert!(err.to_string().contains("outside maxContains"), "{err}");

        let wrapped = json!({
            "type": "array",
            "items": {"type": "integer"},
            "anyOf": [{
                "contains": {"anyOf": [{"maximum": 3}, {"minimum": 10}]},
                "minContains": 1,
                "maxContains": 1
            }]
        });
        let repaired = normalize(&json!(["2", "9"]), &wrapped).expect("wrapped one hit");
        assert_eq!(repaired.value[0], 2);
        let err = normalize(&json!(["9"]), &wrapped).expect_err("wrapped none");
        assert!(err.to_string().contains("misses contains"), "{err}");
    }

    #[test]
    fn nested_contains_applicator_is_not_a_shallow_hit() {
        let one_of = json!({
            "type": "array",
            "items": {"type": "object", "properties": {"n": {"type": "integer"}}},
            "oneOf": [
                {"minItems": 1},
                {
                    "contains": {"properties": {"n": {"anyOf": [{"maximum": 3}]}}},
                    "minContains": 1,
                    "maxContains": 1
                }
            ]
        });
        let err = normalize(&json!([{"n": "9"}, {"n": "1"}]), &one_of).expect_err("two branches");
        assert!(
            err.to_string()
                .contains("matches more than one schema branch"),
            "{err}"
        );

        let root = json!({
            "type": "array",
            "items": {"type": "object", "properties": {"n": {"type": "integer"}}},
            "contains": {"properties": {"n": {"anyOf": [{"maximum": 3}]}}},
            "minContains": 1,
            "maxContains": 1
        });
        let repaired = normalize(&json!([{"n": "9"}, {"n": "1"}]), &root).expect("one real hit");
        assert_eq!(repaired.value[0]["n"], 9);
        assert_eq!(repaired.value[1]["n"], 1);
        let err = normalize(&json!([{"n": "1"}, {"n": "2"}]), &root).expect_err("two real hits");
        assert!(err.to_string().contains("outside maxContains"), "{err}");

        let items = json!({
            "type": "array",
            "items": {"type": "array", "items": {"type": "integer"}},
            "contains": {"items": {"anyOf": [{"maximum": 3}]}},
            "minContains": 0,
            "maxContains": 0
        });
        let repaired = normalize(&json!([["9"]]), &items).expect("zero hits is inside max 0");
        assert_eq!(repaired.value[0][0], 9);
        let err = normalize(&json!([["2"]]), &items).expect_err("one hit over max 0");
        assert!(err.to_string().contains("outside maxContains"), "{err}");
    }

    #[test]
    fn later_dependent_entry_still_rejects_a_coercion() {
        let schema = json!({
            "type": "object",
            "properties": {"n": {"type": "integer"}},
            "dependentSchemas": {
                "a": {"properties": {"s": {"pattern": "^a"}}},
                "m": {"properties": {"n": {"maximum": 3}}}
            }
        });
        let err = normalize(&json!({"n": "9", "a": true, "m": true}), &schema)
            .expect_err("later dependent bound");
        let text = err.to_string();
        assert!(text.contains("'n'"), "{err}");
        assert!(text.contains("outside the schema bounds"), "{err}");
        let repaired = normalize(&json!({"n": "2", "a": true, "m": true}), &schema)
            .expect("inside the later bound");
        assert_eq!(repaired.value["n"], 2);
        let repaired = normalize(&json!({"n": "9", "a": true}), &schema)
            .expect("absent trigger leaves the number");
        assert_eq!(repaired.value["n"], 9);
    }

    #[test]
    fn inconclusive_if_rejects_when_both_sides_miss() {
        let both = json!({
            "type": "integer",
            "if": {"anyOf": [{"minimum": 100}, {"pattern": "^a"}]},
            "then": {"maximum": 3},
            "else": {"maximum": 3}
        });
        let err = normalize(&json!("9"), &both).expect_err("both sides miss");
        assert!(
            err.to_string().contains("outside the schema bounds"),
            "{err}"
        );

        let pattern = json!({
            "type": "integer",
            "if": {"pattern": "^a"},
            "then": {"maximum": 3},
            "else": {"maximum": 3}
        });
        let err = normalize(&json!("9"), &pattern).expect_err("pattern if, both sides miss");
        assert!(
            err.to_string().contains("outside the schema bounds"),
            "{err}"
        );

        let reference = json!({
            "type": "integer",
            "if": {"$ref": "#/$defs/x"},
            "then": {"maximum": 3},
            "else": {"maximum": 3}
        });
        let err = normalize(&json!("9"), &reference).expect_err("ref if, both sides miss");
        assert!(
            err.to_string().contains("outside the schema bounds"),
            "{err}"
        );

        let sibling = json!({
            "type": "integer",
            "allOf": [{"minimum": 0}],
            "if": {"pattern": "^a"},
            "then": {"maximum": 3},
            "else": {"maximum": 3}
        });
        let err = normalize(&json!("9"), &sibling).expect_err("sibling allOf still rechecks");
        assert!(
            err.to_string().contains("outside the schema bounds"),
            "{err}"
        );

        let one_side = json!({
            "type": "integer",
            "if": {"pattern": "^a"},
            "then": {"maximum": 3}
        });
        let repaired = normalize(&json!("9"), &one_side).expect("missing else is not a miss");
        assert_eq!(repaired.value, 9);

        let disagree = json!({
            "type": "integer",
            "if": {"anyOf": [{"minimum": 100}, {"pattern": "^a"}]},
            "then": {"maximum": 3},
            "else": {"minimum": 0}
        });
        let repaired = normalize(&json!("9"), &disagree).expect("one side accepts");
        assert_eq!(repaired.value, 9);
    }

    #[test]
    fn provider_tool_definitions_coerce_a_typed_field() {
        let bare = json!({
            "type": "object",
            "properties": {"a": {"type": "integer"}}
        });
        let refused = json!({
            "type": "object",
            "properties": {"a": {"type": "integer"}},
            "if": {"type": "object"},
            "then": {"properties": {"a": {"maximum": 0}}}
        });
        let raw = r#"{"a":"1"}"#;
        let shapes = [
            (
                json!({"type": "function", "function": {"name": "t", "parameters": bare}}),
                json!({"type": "function", "function": {"name": "t", "parameters": refused}}),
            ),
            (
                json!({"name": "t", "input_schema": bare}),
                json!({"name": "t", "input_schema": refused}),
            ),
            (
                json!({"name": "t", "inputSchema": bare}),
                json!({"name": "t", "inputSchema": refused}),
            ),
        ];
        for (shape, refusal) in &shapes {
            let repaired = repair_args(&RepairRequest::new("t", raw, Some(shape))).expect("coerce");
            assert_eq!(repaired.value["a"], 1, "{shape}");
            let err = normalize(&json!({"a": "5"}), refusal).expect_err("then maximum");
            assert!(
                err.to_string().contains("outside the schema bounds"),
                "{refusal} {err}"
            );
        }
        let not_schema = json!({
            "type": "object",
            "properties": {"a": {"type": "integer"}},
            "not": {"properties": {"a": {"const": 5}}}
        });
        let one = json!({
            "type": "object",
            "properties": {"a": {"type": "integer"}},
            "oneOf": [{"properties": {"a": {"maximum": 0}}}]
        });
        for (schema, needle) in [
            (not_schema, "excluded by not"),
            (one, "outside the schema bounds"),
        ] {
            let wrappers = [
                json!({"type": "function", "function": {"name": "t", "parameters": schema}}),
                json!({"name": "t", "input_schema": schema}),
                json!({"name": "t", "inputSchema": schema}),
            ];
            for wrapper in &wrappers {
                let err = normalize(&json!({"a": "5"}), wrapper).expect_err("applicator");
                let text = err.to_string();
                assert!(text.contains(needle), "{wrapper} {text}");
            }
        }

        let decoy = json!({
            "type": "object",
            "properties": {"a": {"type": "integer"}},
            "function": {"parameters": {"type": "string"}},
            "input_schema": {"type": "string"},
            "inputSchema": {"type": "string"}
        });
        let repaired = repair_args(&RepairRequest::new("t", raw, Some(&decoy))).expect("decoy");
        assert_eq!(repaired.value["a"], 1);
        assert!(
            tool_schema(&decoy)
                .expect("schema with extra keys")
                .is_none()
        );

        let plain = json!({"type": "object", "properties": {"a": {"type": "integer"}}});
        let repaired = repair_args(&RepairRequest::new("t", raw, Some(&plain))).expect("plain");
        assert_eq!(repaired.value["a"], 1);
        assert!(tool_schema(&plain).expect("plain schema").is_none());

        let blank = json!({"type": "function", "parameters": {"type": "object"}});
        let repaired = repair_args(&RepairRequest::new("t", "  ", Some(&blank))).expect("blank");
        assert_eq!(repaired.value, json!({}));

        let missing = json!({"type": "function", "function": {"name": "t"}});
        let err = repair_args(&RepairRequest::new("t", "{}", Some(&missing))).expect_err("openai");
        assert!(
            err.to_string()
                .contains("unrecognized OpenAI tool definition"),
            "{err}"
        );
        let bad_anthropic = json!({"name": "t", "input_schema": "nope"});
        let err = tool_schema(&bad_anthropic).expect_err("anthropic");
        assert!(
            err.to_string()
                .contains("unrecognized Anthropic tool definition"),
            "{err}"
        );
        let bad_mcp = json!({"name": "t", "inputSchema": []});
        let err = tool_schema(&bad_mcp).expect_err("mcp");
        assert!(
            err.to_string().contains("unrecognized MCP tool definition"),
            "{err}"
        );
    }

    #[test]
    fn normalize_with_keeps_embedded_json_and_wrap_scalar_off() {
        let object = json!({
            "type": "object",
            "properties": {"payload": {"type": "object"}}
        });
        let value = json!({"payload": "{\"a\":1}"});
        let kept = normalize(&value, &object).expect("default embedded");
        assert_eq!(kept.value["payload"], "{\"a\":1}");

        let mut options = RepairOptions::new();
        options.embedded_json = true;
        let parsed = normalize_with(&value, &object, options).expect("embedded");
        assert_eq!(parsed.value["payload"]["a"], 1);
        assert!(
            parsed
                .rewrites
                .iter()
                .any(|item| item.kind == RewriteKind::JsonString)
        );

        let strings = json!({"type": "array", "items": {"type": "string"}});
        let kept = normalize(&json!("a"), &strings).expect("default wrap");
        assert_eq!(kept.value, "a");
        options.embedded_json = false;
        options.wrap_scalar = true;
        let wrapped = normalize_with(&json!("a"), &strings, options).expect("wrap");
        assert_eq!(wrapped.value, json!(["a"]));

        let paths = json!({
            "type": "object",
            "properties": {"path": {"type": "string"}}
        });
        let renamed = normalize(&json!({"file": "a.rs"}), &paths).expect("alias on");
        assert_eq!(renamed.value["path"], "a.rs");
        options.wrap_scalar = false;
        options.aliases = false;
        let left = normalize_with(&json!({"file": "a.rs"}), &paths, options).expect("alias off");
        assert_eq!(left.value["file"], "a.rs");
        assert!(left.rewrites.is_empty());
    }

    #[test]
    fn parameters_key_does_not_replace_a_schema() {
        let plain = json!({
            "type": "object",
            "properties": {"n": {"type": "integer"}}
        });
        let repaired = normalize(&json!({"n": "1"}), &plain).expect("integer property");
        assert_eq!(repaired.value["n"], 1);

        let nested = json!({
            "type": "object",
            "properties": {
                "n": {"type": "integer", "parameters": {"type": "string"}}
            }
        });
        let repaired = normalize(&json!({"n": "1"}), &nested).expect("nested parameters");
        assert_eq!(repaired.value["n"], 1);

        let root = json!({"type": "integer", "parameters": {"type": "string"}});
        let repaired = normalize(&json!("1"), &root).expect("root integer");
        assert_eq!(repaired.value, 1);

        let enumerated = json!({"enum": [1], "parameters": {"type": "string"}});
        let repaired = normalize(&json!("1"), &enumerated).expect("enum");
        assert_eq!(repaired.value, 1);

        let constant = json!({"const": 1, "parameters": {"type": "string"}});
        let repaired = normalize(&json!("1"), &constant).expect("const");
        assert_eq!(repaired.value, 1);

        let combined = json!({
            "allOf": [{"type": "integer"}],
            "parameters": {"type": "string"}
        });
        let repaired = normalize(&json!("1"), &combined).expect("allOf");
        assert_eq!(repaired.value, 1);

        let conditioned = json!({
            "type": "integer",
            "if": {"minimum": 0},
            "then": {"maximum": 3},
            "parameters": {"type": "string"}
        });
        let err = normalize(&json!("9"), &conditioned).expect_err("then maximum");
        assert!(
            err.to_string().contains("outside the schema bounds"),
            "{err}"
        );

        let names = json!({
            "additionalProperties": {"type": "integer"},
            "propertyNames": {"maxLength": 1},
            "parameters": {"additionalProperties": {"type": "integer"}}
        });
        let err = normalize(&json!({"ab": "1"}), &names).expect_err("long name");
        assert_eq!(
            err.to_string(),
            "coerced value has a property name outside the schema"
        );

        let extras = json!({
            "type": "object",
            "additionalProperties": {"type": "integer"},
            "parameters": {"patternProperties": {"^n": {"type": "string"}}}
        });
        let repaired = normalize(&json!({"n": "1"}), &extras).expect("additional integer");
        assert_eq!(repaired.value["n"], 1);

        let dependent = json!({
            "type": "object",
            "dependentSchemas": {
                "flag": {"properties": {"n": {"type": "integer"}}}
            },
            "parameters": {"type": "object"}
        });
        let repaired = normalize(&json!({"flag": true, "n": "1"}), &dependent).expect("dependent");
        assert_eq!(repaired.value["n"], 1);

        let items = json!({
            "type": "array",
            "items": {"type": "integer"},
            "parameters": {"items": {"type": "string"}}
        });
        let repaired = normalize(&json!(["1"]), &items).expect("items");
        assert_eq!(repaired.value[0], 1);

        let described = json!({
            "name": "t",
            "description": "read a file",
            "parameters": {
                "type": "object",
                "properties": {"n": {"type": "integer"}}
            }
        });
        let repaired = normalize(&json!({"n": "1"}), &described).expect("tool description");
        assert_eq!(repaired.value["n"], 1);

        let documented = json!({
            "$schema": "https://json-schema.org/draft/2020-12/schema",
            "$defs": {"item": {"type": "string"}},
            "parameters": {"type": "integer"}
        });
        let repaired = normalize(&json!("1"), &documented).expect("schema document");
        assert_eq!(repaired.value, "1");
        assert!(repaired.rewrites.is_empty());

        let legacy = json!({
            "definitions": {"item": {"type": "string"}},
            "parameters": {"type": "integer"}
        });
        let repaired = normalize(&json!("1"), &legacy).expect("draft definitions");
        assert_eq!(repaired.value, "1");
        assert!(repaired.rewrites.is_empty());

        let identified = json!({
            "$id": "https://example.com/schema",
            "input_schema": {"type": "integer"}
        });
        let repaired = normalize(&json!("1"), &identified).expect("id keeps the schema");
        assert_eq!(repaired.value, "1");
        assert!(repaired.rewrites.is_empty());
    }

    #[test]
    fn required_beside_parameters_uses_the_parameter_schema() {
        let parameters = json!({
            "type": "object",
            "properties": {
                "path": {"type": "string"},
                "n": {"type": "integer"}
            }
        });
        let wrapper = json!({
            "name": "read",
            "description": "read a file",
            "required": ["path"],
            "parameters": parameters
        });
        let input = json!({"path": "a.rs", "n": "1"});
        let repaired = normalize(&input, &wrapper).expect("normalize");
        assert_eq!(repaired.value["n"], 1);
        assert_eq!(repaired.value["path"], "a.rs");

        let repaired = repair_args(&RepairRequest::new(
            "read",
            r#"{"path":"a.rs","n":"1"}"#,
            Some(&wrapper),
        ))
        .expect("repair_args");
        assert_eq!(repaired.value["n"], 1);

        let plain = json!({
            "name": "read",
            "description": "read a file",
            "parameters": {
                "type": "object",
                "properties": {
                    "path": {"type": "string"},
                    "n": {"type": "integer"}
                }
            }
        });
        let repaired = normalize(&input, &plain).expect("without required");
        assert_eq!(repaired.value["n"], 1);

        let root = json!({"type": "integer", "parameters": {"type": "string"}});
        let repaired = normalize(&json!("1"), &root).expect("root integer");
        assert_eq!(repaired.value, 1);

        let kept = json!({
            "type": "object",
            "properties": {"n": {"type": "integer"}},
            "required": ["n"],
            "parameters": {"type": "string"}
        });
        let repaired = normalize(&json!({"n": "1"}), &kept).expect("properties stay");
        assert_eq!(repaired.value["n"], 1);

        let documented = json!({
            "$schema": "https://json-schema.org/draft/2020-12/schema",
            "required": ["n"],
            "parameters": {"type": "integer"}
        });
        let repaired = normalize(&json!("1"), &documented).expect("schema document");
        assert_eq!(repaired.value, "1");

        let listed = json!({
            "name": "read",
            "description": "lines",
            "required": ["path"],
            "parameters": {"type": "array"}
        });
        let repaired =
            repair_args(&RepairRequest::new("read", "  ", Some(&listed))).expect("blank array");
        assert_eq!(repaired.value, json!([]));

        let inner = json!({
            "type": "object",
            "properties": {
                "path": {"type": "string"},
                "n": {"type": "integer"}
            }
        });
        for wrapper in [
            json!({"name": "read", "required": ["path"], "input_schema": inner.clone()}),
            json!({"name": "read", "required": ["path"], "inputSchema": inner.clone()}),
            json!({
                "type": "function",
                "required": ["path"],
                "parameters": inner
            }),
        ] {
            let repaired = normalize(&input, &wrapper).expect("wrapper");
            assert_eq!(repaired.value["n"], 1, "{wrapper}");
        }
    }

    #[test]
    fn parameters_wrapper_keeps_if_not_and_one_of() {
        let input = json!({"a": "5"});

        fn same_refusal(input: &Value, bare: Value, phrase: &str) {
            let err = normalize(input, &bare).expect_err("bare schema");
            assert!(err.to_string().contains(phrase), "bare {err}");
            let wrapped = json!({"name": "t", "parameters": bare});
            let err = normalize(input, &wrapped).expect_err("parameters wrapper");
            assert!(err.to_string().contains(phrase), "wrapped {err}");
        }

        same_refusal(
            &input,
            json!({
                "type": "object",
                "properties": {"a": {"type": "integer"}},
                "if": {"type": "object"},
                "then": {"properties": {"a": {"maximum": 0}}}
            }),
            "outside the schema bounds",
        );
        same_refusal(
            &input,
            json!({
                "type": "object",
                "properties": {"a": {"type": "integer"}},
                "not": {"properties": {"a": {"const": 5}}}
            }),
            "excluded by not",
        );
        same_refusal(
            &input,
            json!({
                "type": "object",
                "properties": {"a": {"type": "integer"}},
                "oneOf": [{"properties": {"a": {"maximum": 0}}}]
            }),
            "outside the schema bounds",
        );

        let allowed = json!({
            "type": "object",
            "properties": {"a": {"type": "integer"}},
            "then": {"properties": {"a": {"maximum": 10}}},
            "if": {"type": "object"}
        });
        let repaired = normalize(&input, &allowed).expect("bare inside the bound");
        assert_eq!(repaired.value["a"], 5);
        let wrapped = json!({"name": "t", "parameters": allowed});
        let repaired = normalize(&input, &wrapped).expect("wrapped inside the bound");
        assert_eq!(repaired.value["a"], 5);
    }

    #[test]
    fn normalize_stops_past_the_depth_limit() {
        fn nest_arrays(levels: usize) -> Value {
            let mut value = Value::Array(Vec::new());
            for _ in 1..levels {
                value = Value::Array(vec![value]);
            }
            value
        }
        fn nest_objects(levels: usize) -> Value {
            let mut value = Value::Object(serde_json::Map::new());
            for _ in 1..levels {
                let mut map = serde_json::Map::new();
                map.insert("a".to_string(), value);
                value = Value::Object(map);
            }
            value
        }

        let limit = schema::NORMALIZE_DEPTH_LIMIT;
        let array_schema = json!({"type": "array"});
        let at_limit = normalize(&nest_arrays(limit), &array_schema).expect("array at the limit");
        assert!(at_limit.value.is_array());
        let mut leaf = json!(1);
        for _ in 0..limit {
            leaf = Value::Array(vec![leaf]);
        }
        let kept = normalize(&leaf, &array_schema).expect("number inside the limit");
        assert!(kept.value.is_array());
        let err =
            normalize(&nest_arrays(limit + 1), &array_schema).expect_err("array past the limit");
        assert!(err.to_string().contains("nested too deeply"), "{err}");

        let object_schema = json!({"type": "object"});
        let err =
            normalize(&nest_objects(limit + 1), &object_schema).expect_err("object past the limit");
        assert!(err.to_string().contains("nested too deeply"), "{err}");

        let mut raw = String::new();
        for _ in 0..(limit + 8) {
            raw.push('[');
        }
        raw.push('1');
        for _ in 0..(limit + 8) {
            raw.push(']');
        }
        let err = repair_args(&RepairRequest {
            tool_name: "deep",
            raw: &raw,
            schema: Some(&array_schema),
            options: RepairOptions::default(),
        })
        .expect_err("repair_args past the parse limit");
        assert!(matches!(err, RepairError::Unfixable(_)), "{err:?}");
    }

    #[test]
    fn later_array_element_still_rejects_a_coercion() {
        let prefix = json!({
            "type": "array",
            "prefixItems": [{"type": "integer"}, {"type": "integer"}],
            "anyOf": [{
                "prefixItems": [
                    {"anyOf": [{"minimum": 100}, {"pattern": "^a"}]},
                    {"anyOf": [{"maximum": 3}, {"minimum": 10}]}
                ]
            }]
        });
        let err = normalize(&json!(["1", "9"]), &prefix).expect_err("later prefix misses");
        let text = err.to_string();
        assert!(text.contains("[1]"), "{err}");
        assert!(text.contains("outside the schema bounds"), "{err}");
        let repaired = normalize(&json!(["2", "2"]), &prefix).expect("later prefix accepts");
        assert_eq!(repaired.value[0], 2);
        assert_eq!(repaired.value[1], 2);

        let items = json!({
            "type": "array",
            "items": {"type": "integer"},
            "anyOf": [{
                "items": {"allOf": [{"maximum": 3}, {"pattern": "^a"}]}
            }]
        });
        let err = normalize(&json!(["2", "9"]), &items).expect_err("later item misses");
        let text = err.to_string();
        assert!(text.contains("[1]"), "{err}");
        assert!(text.contains("outside the schema bounds"), "{err}");
        let err = normalize(&json!(["9", "2"]), &items).expect_err("first item misses");
        assert!(err.to_string().contains("[0]"), "{err}");
        let repaired =
            normalize(&json!(["2", "1"]), &items).expect("pattern does not invent a miss");
        assert_eq!(repaired.value[0], 2);
        assert_eq!(repaired.value[1], 1);
    }

    #[test]
    fn unevaluable_keyword_does_not_hide_a_later_slot() {
        let prefix = json!({
            "type": "array",
            "prefixItems": [{"type": "integer"}, {"type": "integer"}],
            "anyOf": [{
                "prefixItems": [{"pattern": "^a"}, {"maximum": 3}]
            }]
        });
        let err = normalize(&json!(["1", "9"]), &prefix).expect_err("later slot");
        let text = err.to_string();
        assert!(text.contains("[1]"), "{err}");
        assert!(text.contains("outside the schema bounds"), "{err}");
        let repaired = normalize(&json!(["2", "2"]), &prefix).expect("later slot accepts");
        assert_eq!(repaired.value[0], 2);
        assert_eq!(repaired.value[1], 2);

        let dependents = json!({
            "type": "object",
            "properties": {"n": {"type": "integer"}},
            "anyOf": [{
                "dependentSchemas": {
                    "a": {"properties": {"s": {"pattern": "^a"}}},
                    "m": {"properties": {"n": {"maximum": 3}}}
                }
            }]
        });
        let err = normalize(&json!({"n": "9", "a": true, "m": true}), &dependents)
            .expect_err("later dependent");
        let text = err.to_string();
        assert!(text.contains("'n'"), "{err}");
        assert!(text.contains("outside the schema bounds"), "{err}");
        let repaired = normalize(&json!({"n": "2", "a": true, "m": true}), &dependents)
            .expect("later dependent accepts");
        assert_eq!(repaired.value["n"], 2);

        let extra = json!({
            "type": "array",
            "prefixItems": [{"type": "integer"}],
            "anyOf": [{
                "prefixItems": [{"pattern": "^a"}],
                "items": false
            }]
        });
        let err = normalize(&json!(["1", "2"]), &extra).expect_err("extra item");
        assert!(
            err.to_string()
                .contains("array item is past the tuple schema"),
            "{err}"
        );
        let repaired = normalize(&json!(["1"]), &extra).expect("single item");
        assert_eq!(repaired.value[0], 1);

        let capped = json!({
            "type": "array",
            "items": {"type": "integer"},
            "anyOf": [{
                "items": {"pattern": "^a"},
                "maxItems": 0
            }]
        });
        let err = normalize(&json!(["1"]), &capped).expect_err("maxItems");
        assert!(err.to_string().contains("outside the schema size"), "{err}");

        let contains = json!({
            "type": "array",
            "items": {"type": "integer"},
            "anyOf": [{
                "prefixItems": [{"pattern": "^a"}],
                "contains": {"maximum": 3},
                "minContains": 1
            }]
        });
        let err = normalize(&json!(["9"]), &contains).expect_err("contains");
        assert!(err.to_string().contains("misses contains"), "{err}");
        let repaired = normalize(&json!(["2"]), &contains).expect("contains accepts");
        assert_eq!(repaired.value[0], 2);
    }

    #[test]
    fn exact_float_matches_one_const_or_enum_number() {
        let value: serde_json::Value = serde_json::from_str("1.0").unwrap();
        let repaired = normalize(&value, &json!({"const": 1})).expect("const");
        assert_eq!(repaired.value.as_i64(), Some(1));
        assert!(
            repaired
                .rewrites
                .iter()
                .any(|rewrite| rewrite.detail.contains("const"))
        );

        let repaired = normalize(&value, &json!({"enum": [1, 2]})).expect("enum");
        assert_eq!(repaired.value.as_i64(), Some(1));

        let kept = normalize(&value, &json!({"const": 2})).expect("other");
        assert!(kept.value.as_i64().is_none());
        assert!(kept.rewrites.is_empty());

        let fraction: serde_json::Value = serde_json::from_str("1.5").unwrap();
        let kept = normalize(&fraction, &json!({"enum": [1, 2]})).expect("fraction");
        assert!(kept.value.as_i64().is_none());
        assert!(kept.rewrites.is_empty());

        let same: serde_json::Value = serde_json::from_str(r#"{"enum":[1.0,2]}"#).unwrap();
        let repaired = normalize(&value, &same).expect("already");
        assert!(repaired.value.as_i64().is_none());
        assert!(repaired.rewrites.is_empty());
    }

    #[test]
    fn const_and_enum_coerce_one_matching_string() {
        let repaired = normalize(&json!("1"), &json!({"enum": [1, 2]})).expect("enum");
        assert_eq!(repaired.value, 1);
        assert!(
            repaired
                .rewrites
                .iter()
                .any(|rewrite| rewrite.detail.contains("enum"))
        );

        let repaired = normalize(&json!("TRUE"), &json!({"enum": [true, false]})).expect("bool");
        assert_eq!(repaired.value, true);

        let repaired = normalize(&json!(" null "), &json!({"const": null})).expect("null");
        assert!(repaired.value.is_null());

        let repaired = normalize(&json!("1e2"), &json!({"enum": [100, 200]})).expect("scientific");
        assert_eq!(repaired.value, 100);

        let repaired = normalize(&json!("1.0"), &json!({"const": 1})).expect("zero fraction");
        assert_eq!(repaired.value, 1);

        let kept = normalize(&json!("1"), &json!({"enum": ["1", 1]})).expect("both");
        assert_eq!(kept.value, "1");
        assert!(kept.rewrites.is_empty());

        let kept = normalize(&json!("1"), &json!({"const": 1, "enum": ["1"]})).expect("conflict");
        assert_eq!(kept.value, "1");
        assert!(kept.rewrites.is_empty());

        let kept = normalize(&json!("1"), &json!({"type": "string", "enum": [1, 2]}))
            .expect("string type");
        assert_eq!(kept.value, "1");
        assert!(kept.rewrites.is_empty());

        let kept = normalize(&json!("01"), &json!({"enum": [1]})).expect("leading zero");
        assert_eq!(kept.value, "01");
        assert!(kept.rewrites.is_empty());

        let kept = normalize(&json!("hello"), &json!({"enum": [1]})).expect("no match");
        assert_eq!(kept.value, "hello");
        assert!(kept.rewrites.is_empty());

        let kept = normalize(&json!("1.5"), &json!({"const": 1})).expect("fraction");
        assert_eq!(kept.value, "1.5");
        assert!(kept.rewrites.is_empty());
    }

    #[test]
    fn exact_float_is_an_integer_when_the_schema_says_integer() {
        let schema = json!({"type": "object", "properties": {"n": {"type": "integer"}}});
        let value: serde_json::Value = serde_json::from_str(r#"{"n":1.0}"#).unwrap();
        let repaired = normalize(&value, &schema).expect("coerce");
        assert_eq!(repaired.value["n"].as_i64(), Some(1));
        assert!(
            repaired
                .rewrites
                .iter()
                .any(|rewrite| rewrite.detail.contains("integer number"))
        );

        let negative: serde_json::Value = serde_json::from_str(r#"{"n":-2.0}"#).unwrap();
        let repaired = normalize(&negative, &schema).expect("negative");
        assert_eq!(repaired.value["n"].as_i64(), Some(-2));

        let hundred: serde_json::Value = serde_json::from_str(r#"{"n":1e2}"#).unwrap();
        let repaired = normalize(&hundred, &schema).expect("scientific");
        assert_eq!(repaired.value["n"].as_i64(), Some(100));

        let fraction: serde_json::Value = serde_json::from_str(r#"{"n":1.5}"#).unwrap();
        let repaired = normalize(&fraction, &schema).expect("keep fraction");
        assert!(repaired.value["n"].as_i64().is_none());
        assert!(repaired.rewrites.is_empty());

        let already: serde_json::Value = serde_json::from_str(r#"{"n":1}"#).unwrap();
        let repaired = normalize(&already, &schema).expect("already");
        assert_eq!(repaired.value["n"].as_i64(), Some(1));
        assert!(repaired.rewrites.is_empty());

        let wide = json!({
            "type": "object",
            "properties": {"n": {"type": ["integer", "number"]}}
        });
        let repaired = normalize(&value, &wide).expect("union");
        assert!(repaired.value["n"].as_i64().is_none());
        assert!(repaired.rewrites.is_empty());

        let huge: serde_json::Value = serde_json::from_str(r#"{"n":1e20}"#).unwrap();
        let repaired = normalize(&huge, &schema).expect("huge");
        assert!(repaired.value["n"].as_i64().is_none());
        assert!(repaired.rewrites.is_empty());
    }

    #[test]
    fn zero_fraction_integer_string_is_coerced() {
        let schema = json!({
            "type": "object",
            "properties": {
                "n": {"type": "integer"},
                "s": {"type": ["integer", "string"]}
            }
        });
        let repaired = normalize(&json!({"n": "3.0", "s": "4.0"}), &schema).expect("fraction");
        assert_eq!(repaired.value["n"], 3);
        assert_eq!(repaired.value["s"], "4.0");
        assert!(
            repaired
                .rewrites
                .iter()
                .any(|rewrite| rewrite.detail == "integer string 3.0")
        );
        let repaired = normalize(&json!({"n": "-2.000"}), &schema).expect("negative");
        assert_eq!(repaired.value["n"], -2);
        let repaired = normalize(&json!({"n": "+3.0"}), &schema).expect("plus");
        assert_eq!(repaired.value["n"], 3);
        let repaired = normalize(&json!({"n": " 0.0\n"}), &schema).expect("zero");
        assert_eq!(repaired.value["n"], 0);
        let repaired = normalize(&json!({"n": "1_000.00"}), &schema).expect("underscores");
        assert_eq!(repaired.value["n"], 1000);
        let repaired = normalize(&json!({"n": "3.10"}), &schema).expect("keep fraction");
        assert_eq!(repaired.value["n"], "3.10");
        let repaired = normalize(&json!({"n": "03.0"}), &schema).expect("keep leading zero");
        assert_eq!(repaired.value["n"], "03.0");
        let repaired = normalize(&json!({"n": "1e2"}), &schema).expect("keep scientific");
        assert_eq!(repaired.value["n"], "1e2");
    }

    #[test]
    fn tuple_items_coerce_by_position() {
        let schema = json!({
            "type": "array",
            "items": [{"type": "integer"}, {"type": "boolean"}]
        });
        let repaired = normalize(&json!(["1", " true "]), &schema).expect("tuple");
        assert_eq!(repaired.value[0], 1);
        assert_eq!(repaired.value[1], true);
        let repaired = normalize(&json!(["1", "true", "x"]), &schema).expect("extra");
        assert_eq!(repaired.value[2], "x");

        let closed = json!({
            "type": "array",
            "items": [{"type": "integer"}],
            "additionalItems": false
        });
        let err = normalize(&json!(["1", "no"]), &closed).unwrap_err();
        assert!(matches!(err, RepairError::Ambiguous(_)), "{err:?}");
        let repaired = normalize(&json!(["4"]), &closed).expect("exact");
        assert_eq!(repaired.value[0], 4);

        let prefix = json!({
            "type": "array",
            "prefixItems": [{"type": "integer"}],
            "items": {"type": "boolean"}
        });
        let repaired = normalize(&json!(["2", "false"]), &prefix).expect("prefix");
        assert_eq!(repaired.value[0], 2);
        assert_eq!(repaired.value[1], false);

        let every = json!({"type": "array", "items": {"type": "integer"}});
        let repaired = normalize(&json!(["2", "3"]), &every).expect("every");
        assert_eq!(repaired.value[0], 2);
        assert_eq!(repaired.value[1], 3);
    }

    #[test]
    fn array_items_apply_without_a_type_keyword() {
        let schema = json!({"items": {"type": "integer"}});
        let repaired = normalize(&json!(["1", "2"]), &schema).expect("items");
        assert_eq!(repaired.value[0], 1);
        assert_eq!(repaired.value[1], 2);
        let repaired = normalize(&json!({"a": "1"}), &schema).expect("object");
        assert_eq!(repaired.value["a"], "1");

        let tuple = json!({"items": [{"type": "integer"}, {"type": "boolean"}]});
        let repaired = normalize(&json!(["3", "false"]), &tuple).expect("tuple");
        assert_eq!(repaired.value[0], 3);
        assert_eq!(repaired.value[1], false);

        let prefix = json!({
            "prefixItems": [{"type": "integer"}],
            "items": {"type": "boolean"}
        });
        let repaired = normalize(&json!(["4", "true"]), &prefix).expect("prefix");
        assert_eq!(repaired.value[0], 4);
        assert_eq!(repaired.value[1], true);

        let object = json!({"type": "object", "items": {"type": "integer"}});
        let repaired = normalize(&json!(["1"]), &object).expect("keep");
        assert_eq!(repaired.value[0], "1");
    }

    #[test]
    fn empty_fraction_string_is_an_integer() {
        let schema = json!({
            "type": "object",
            "properties": {
                "n": {"type": "integer"},
                "s": {"type": ["integer", "string"]}
            }
        });
        let repaired = normalize(&json!({"n": "1.", "s": "2."}), &schema).expect("empty fraction");
        assert_eq!(repaired.value["n"], 1);
        assert_eq!(repaired.value["s"], "2.");
        let repaired = normalize(&json!({"n": "-2."}), &schema).expect("negative");
        assert_eq!(repaired.value["n"], -2);
        let repaired = normalize(&json!({"n": "01."}), &schema).expect("leading zero");
        assert_eq!(repaired.value["n"], "01.");
        let repaired = normalize(&json!({"n": "1.e2"}), &schema).expect("scientific");
        assert_eq!(repaired.value["n"], "1.e2");
        let number = json!({"type": "object", "properties": {"n": {"type": "number"}}});
        let repaired = normalize(&json!({"n": "1."}), &number).expect("number");
        assert_eq!(repaired.value["n"], 1);
        let repaired = normalize(&json!({"n": ".5"}), &number).expect("leading dot");
        assert_eq!(repaired.value["n"], ".5");
    }

    #[test]
    fn null_string_is_coerced_when_the_schema_is_null() {
        let schema = json!({
            "type": "object",
            "properties": {
                "z": {"type": "null"},
                "s": {"type": ["null", "string"]},
                "b": {"type": "boolean"}
            }
        });
        let repaired =
            normalize(&json!({"z": " null ", "s": "null", "b": "null"}), &schema).expect("null");
        assert!(repaired.value["z"].is_null());
        assert_eq!(repaired.value["s"], "null");
        assert_eq!(repaired.value["b"], "null");
        assert!(repaired.rewrites.iter().any(|rewrite| {
            rewrite.kind == RewriteKind::NullString && rewrite.detail == "null string null"
        }));
        let repaired = normalize(&json!({"z": "NULL"}), &schema).expect("upper");
        assert!(repaired.value["z"].is_null());
        let repaired = normalize(&json!({"z": "None"}), &schema).expect("none");
        assert_eq!(repaired.value["z"], "None");
        let repaired = normalize(&json!({"z": "null story"}), &schema).expect("story");
        assert_eq!(repaired.value["z"], "null story");
    }

    #[test]
    fn unary_plus_before_a_number_is_stripped() {
        match repair_json("{a: +1, b: + 1.5, c: -2}") {
            RepairOutcome::Repaired { value, .. } => {
                assert_eq!(value["a"], 1);
                assert_eq!(value["b"], 1.5);
                assert_eq!(value["c"], -2);
            }
            other => panic!("expected Repaired, got {other:?}"),
        }
        assert!(matches!(
            repair_json("{a: 1+2}"),
            RepairOutcome::Unfixable(_)
        ));
        assert!(matches!(
            repair_json(r#"{"a": "+1"}"#),
            RepairOutcome::Valid(_)
        ));
    }

    #[test]
    fn quoted_uppercase_after_a_short_escape_keeps_a_later_separator() {
        match repair_json(r#"{"note":"C:\nWork\file.txt"}"#) {
            RepairOutcome::Repaired { value, .. } => {
                assert_eq!(value["note"], "C:\\nWork\\file.txt");
            }
            other => panic!("quoted drive -> {other:?}"),
        }
        match repair_json(r#"{note: C:\nWork\file.txt}"#) {
            RepairOutcome::Repaired { value, .. } => {
                assert_eq!(value["note"], "C:\\nWork\\file.txt");
            }
            other => panic!("unquoted drive -> {other:?}"),
        }
        match repair_json(r#"{"note":"Q:\nWhat"}"#) {
            RepairOutcome::Valid(value) => assert_eq!(value["note"], "Q:\nWhat"),
            other => panic!("quoted label -> {other:?}"),
        }
    }

    #[test]
    fn relative_path_with_a_space_keeps_the_backslash() {
        fn text(raw: &str) -> String {
            match repair_json(raw) {
                RepairOutcome::Valid(value) | RepairOutcome::Repaired { value, .. } => {
                    value["path"].as_str().expect("path").to_string()
                }
                other => panic!("{raw:?} -> {other:?}"),
            }
        }

        assert_eq!(text(r#"{"path":"src\new file.txt"}"#), "src\\new file.txt");
        assert_eq!(text(r#"{path: src\new file.txt}"#), "src\\new file.txt");
        assert_eq!(
            text(r#"{"path":"src\temp file.txt"}"#),
            "src\\temp file.txt"
        );
        assert_eq!(text(r#"{"path":".\new file.txt"}"#), ".\\new file.txt");
        assert_eq!(text(r#"{"path":"src\notes.txt"}"#), "src\\notes.txt");
        assert_eq!(text(r#"{"path":"src\bin\tool.exe"}"#), "src\\bin\\tool.exe");
    }

    #[test]
    fn path_key_does_not_treat_a_bare_drive_prefix_as_separators() {
        let schema = json!({
            "type": "object",
            "properties": {"path": {"type": "string"}}
        });
        let hello = json!({"path": "C: hello\n"});
        assert_eq!(
            normalize(&hello, &schema).expect("hello").value["path"],
            "C: hello\n"
        );
        let label = json!({"path": "Q:\nWhat"});
        assert_eq!(
            normalize(&label, &schema).expect("label").value["path"],
            "Q:\nWhat"
        );
        let dotted = json!({"path": "C:\nWhat.txt"});
        assert_eq!(
            normalize(&dotted, &schema).expect("dotted").value["path"],
            "C:\\nWhat.txt"
        );
    }

    fn args(raw: &str, schema: &Value) -> Repaired {
        repair_args(&RepairRequest::new("tool", raw, Some(schema))).expect(raw)
    }

    #[test]
    fn a_string_property_keeps_an_unquoted_phrase() {
        let schema = json!({
            "type": "object",
            "properties": {
                "command": {"type": "string"},
                "timeout": {"type": "integer"},
                "note": {"type": "string"},
                "title": {"type": "string"}
            }
        });
        let repaired = args("{command: echo hi}", &schema);
        assert_eq!(repaired.value["command"], "echo hi");
        let repaired = args("{command: echo \"hi there\"}", &schema);
        assert_eq!(repaired.value["command"], "echo \"hi there\"");
        let repaired = args("{command: echo 'hi there'}", &schema);
        assert_eq!(repaired.value["command"], "echo 'hi there'");
        let repaired = args("{command: echo hi && echo bye}", &schema);
        assert_eq!(repaired.value["command"], "echo hi && echo bye");
        let repaired = args("{command: echo hi, timeout: 3}", &schema);
        assert_eq!(repaired.value["command"], "echo hi");
        assert_eq!(repaired.value["timeout"], 3);
        let repaired = args(
            r"{command: dir C:\Windows\System32\cmd.exe, timeout: 3}",
            &schema,
        );
        assert_eq!(
            repaired.value["command"],
            "dir C:\\Windows\\System32\\cmd.exe"
        );
        assert_eq!(repaired.value["timeout"], 3);
        let repaired = args("{note: see http://example.com/a}", &schema);
        assert_eq!(repaired.value["note"], "see http://example.com/a");
        assert!(matches!(
            repair_json("{title: rock 'n' roll}"),
            RepairOutcome::Unfixable(_)
        ));
        let repaired = args("{title: rock 'n' roll}", &schema);
        assert_eq!(repaired.value["title"], "rock 'n' roll");
        assert!(matches!(
            repair_json("{command: echo hi}"),
            RepairOutcome::Unfixable(_)
        ));
        assert!(matches!(
            repair_json("{a: hello world}"),
            RepairOutcome::Unfixable(_)
        ));
    }

    #[test]
    fn a_hex_token_in_a_string_property_stays_text() {
        let string_schema = json!({
            "type": "object",
            "properties": {"command": {"type": "string"}}
        });
        let integer_schema = json!({
            "type": "object",
            "properties": {"command": {"type": "integer"}}
        });
        let repaired = args("{command: 0x10}", &string_schema);
        assert_eq!(repaired.value["command"], "0x10");
        let repaired = args("{command: 0x10}", &integer_schema);
        assert_eq!(repaired.value["command"], 16);
        assert!(matches!(
            repair_json("{command: 0x10}"),
            RepairOutcome::Repaired { value, .. } if value["command"] == 16
        ));
        assert!(matches!(
            repair_json("{command: 0x}"),
            RepairOutcome::Unfixable(_)
        ));
    }

    #[test]
    fn a_duration_suffix_on_an_integer_is_that_integer() {
        let schema = json!({
            "type": "object",
            "properties": {"timeout": {"type": "integer"}}
        });
        let repaired = args("{timeout: 3s}", &schema);
        assert_eq!(repaired.value["timeout"], 3);
        let repaired = normalize(&json!({"timeout": "30s"}), &schema).expect("30s");
        assert_eq!(repaired.value["timeout"], 30);
        assert!(
            repaired
                .rewrites
                .iter()
                .any(|item| item.detail == "integer string 30s"),
            "{:?}",
            repaired.rewrites
        );
        let both = json!({
            "type": "object",
            "properties": {"timeout": {"type": ["string", "integer"]}}
        });
        let repaired = normalize(&json!({"timeout": "30s"}), &both).expect("union");
        assert_eq!(repaired.value["timeout"], "30s");
        for raw in ["{timeout: 3sec}", "{timeout: 3m}", "{timeout: 3S}"] {
            assert!(
                repair_args(&RepairRequest::new("tool", raw, Some(&schema))).is_err(),
                "{raw}"
            );
        }
    }

    #[test]
    fn yes_no_and_one_coerce_to_a_boolean() {
        let schema = json!({"type": "boolean"});
        for (text, bit, word) in [
            ("yes", true, "yes"),
            ("YES", true, "yes"),
            ("no", false, "no"),
            ("1", true, "1"),
            ("0", false, "0"),
        ] {
            let repaired = normalize(&json!(text), &schema).expect(text);
            assert_eq!(repaired.value, bit, "{text}");
            assert!(
                repaired
                    .rewrites
                    .iter()
                    .any(|item| item.detail == format!("boolean string {word}")),
                "{text} {:?}",
                repaired.rewrites
            );
        }
        for text in ["2", "true story", "01", "on"] {
            let repaired = normalize(&json!(text), &schema).expect(text);
            assert_eq!(repaired.value, text);
        }
        let union = json!({"type": ["boolean", "string"]});
        let repaired = normalize(&json!("yes"), &union).expect("union");
        assert_eq!(repaired.value, "yes");
    }

    #[test]
    fn a_string_enum_matches_one_ascii_case() {
        let schema = json!({"type": "string", "enum": ["add", "list"]});
        let repaired = normalize(&json!("List"), &schema).expect("list");
        assert_eq!(repaired.value, "list");
        assert!(
            repaired
                .rewrites
                .iter()
                .any(|item| item.detail == "enum list"),
            "{:?}",
            repaired.rewrites
        );
        let repaired = normalize(&json!("add"), &schema).expect("exact");
        assert_eq!(repaired.value, "add");
        assert!(repaired.rewrites.is_empty(), "{:?}", repaired.rewrites);
        let both = json!({"type": "string", "enum": ["add", "Add"]});
        let repaired = normalize(&json!("ADD"), &both).expect("two");
        assert_eq!(repaired.value, "ADD");
        let boolean = json!({"type": "boolean"});
        let repaired = normalize(&json!("TRUE"), &boolean).expect("true");
        assert_eq!(repaired.value, true);
    }

    #[test]
    fn format_and_content_keywords_are_evaluated() {
        let email = json!({"type": "string", "format": "email"});
        assert_eq!(
            normalize(&json!("a@b.co"), &email).expect("email").value,
            "a@b.co"
        );
        assert!(
            normalize(&json!("not-an-email"), &email)
                .expect_err("email")
                .to_string()
                .contains("value does not match format")
        );
        let ip = json!({"type": "string", "format": "ipv4"});
        assert_eq!(
            normalize(&json!("127.0.0.1"), &ip).expect("ip").value,
            "127.0.0.1"
        );
        assert!(
            normalize(&json!("999.1.1.1"), &ip)
                .expect_err("ip")
                .to_string()
                .contains("value does not match format")
        );
        let int64 = json!({"type": "integer", "format": "int64"});
        assert_eq!(normalize(&json!("1"), &int64).expect("int64").value, 1);
        assert!(
            normalize(&json!(9223372036854775808u64), &int64)
                .expect_err("huge")
                .to_string()
                .contains("format")
        );
        let date = json!({"type": "string", "format": "date"});
        assert!(
            normalize(&json!("b"), &date)
                .expect_err("date")
                .to_string()
                .contains("format was not evaluated")
        );
        let custom = json!({"type": "string", "format": "email-address-custom"});
        assert!(
            normalize(&json!("a@b.co"), &custom)
                .expect_err("custom")
                .to_string()
                .contains("format was not evaluated")
        );
        let b64 = json!({"type": "string", "contentEncoding": "base64"});
        assert_eq!(normalize(&json!("YQ=="), &b64).expect("b64").value, "YQ==");
        assert!(
            normalize(&json!("!!!"), &b64)
                .expect_err("b64")
                .to_string()
                .contains("contentEncoding")
        );
        let url = json!({"type": "string", "contentEncoding": "base64url"});
        assert_eq!(normalize(&json!("YQ"), &url).expect("url").value, "YQ");
        assert!(
            normalize(&json!("!!!"), &url)
                .expect_err("url")
                .to_string()
                .contains("contentEncoding")
        );
        let plain = json!({"type": "string", "contentMediaType": "text/plain"});
        assert_eq!(normalize(&json!("hi"), &plain).expect("plain").value, "hi");
        let content = json!({
            "type": "string",
            "contentMediaType": "application/json",
            "contentSchema": {"type": "integer"}
        });
        let err = normalize(&json!("nope"), &content).expect_err("content");
        assert!(err.to_string().contains("contentSchema"), "{err}");
        assert_eq!(normalize(&json!("1"), &content).expect("kept").value, "1");
    }

    #[test]
    fn an_unchanged_value_still_checks_property_names() {
        let schema = json!({"propertyNames": {"pattern": "^a"}});
        let err = normalize(&json!({"b": 1}), &schema).expect_err("miss");
        assert!(err.to_string().contains("propertyNames"), "{err}");
        assert_eq!(
            normalize(&json!({"a": 1}), &schema).expect("hit").value["a"],
            1
        );
        let length = json!({"propertyNames": {"maxLength": 1}});
        let kept = normalize(&json!({"ab": 1}), &length).expect("length");
        assert_eq!(kept.value["ab"], 1);
        assert!(kept.rewrites.is_empty());
    }

    fn path_schema() -> Value {
        json!({
            "type": "object",
            "properties": {"path": {"type": "string"}}
        })
    }

    #[test]
    fn filepath_alias_matches_any_ascii_case() {
        let schema = path_schema();
        for key in ["filepath", "filePath", "FilePath", "FILEPATH"] {
            let repaired = normalize(&json!({key: "a.rs"}), &schema).expect(key);
            assert_eq!(repaired.value["path"], "a.rs", "{key}");
            assert!(
                repaired
                    .rewrites
                    .iter()
                    .any(|item| item.detail == format!("renamed {key} to path")),
                "{key} {:?}",
                repaired.rewrites
            );
        }
    }

    #[test]
    fn filename_pathname_and_file_hyphen_path_rename_to_path() {
        let schema = path_schema();
        for key in ["filename", "pathName", "file-path"] {
            let repaired = normalize(&json!({key: "a.rs"}), &schema).expect(key);
            assert_eq!(repaired.value["path"], "a.rs", "{key}");
        }
        for key in ["fileName", "cmd", "text"] {
            let repaired = normalize(&json!({key: "a.rs"}), &schema).expect(key);
            assert_eq!(repaired.value[key], "a.rs", "{key}");
            assert!(repaired.value.get("path").is_none(), "{key}");
        }
        let two = json!({
            "type": "object",
            "properties": {
                "path": {"type": "string"},
                "file": {"type": "string"}
            }
        });
        let err = normalize(&json!({"filepath": "a.rs"}), &two).expect_err("two paths");
        assert!(matches!(err, RepairError::Ambiguous(_)), "{err}");
    }

    #[test]
    fn a_disagreeing_alias_keeps_the_canonical_key() {
        let schema = json!({
            "type": "object",
            "properties": {
                "path": {"type": "string"}
            }
        });
        let repaired = normalize(&json!({"path": "a.rs", "file": "b.rs"}), &schema).expect("drop");
        assert_eq!(repaired.value["path"], "a.rs");
        assert!(repaired.value.get("file").is_none());
        assert!(
            repaired
                .rewrites
                .iter()
                .any(|item| item.detail == "dropped alias file")
        );
    }

    #[test]
    fn parameters_wrapper_checks_a_typed_pattern() {
        let inner = json!({"type": "string", "pattern": "^a$"});
        let err = normalize(&json!("b"), &inner).expect_err("inner pattern");
        assert!(
            err.to_string().contains("value does not match pattern"),
            "{err}"
        );
        let wrapped = json!({"name": "t", "parameters": inner});
        let err = normalize(&json!("b"), &wrapped).expect_err("parameters wrapper");
        assert!(
            err.to_string().contains("value does not match pattern"),
            "{err}"
        );
        let kept = normalize(&json!("a"), &wrapped).expect("match");
        assert_eq!(kept.value, "a");
    }

    #[test]
    fn false_if_schema_selects_else() {
        let schema = json!({
            "if": false,
            "then": {"const": 1},
            "else": {"type": "integer"}
        });
        let repaired = normalize(&json!("2"), &schema).expect("else");
        assert_eq!(repaired.value, 2);
    }

    #[test]
    fn path_alias_keeps_windows_separators() {
        let schema = json!({
            "type": "object",
            "properties": {"path": {"type": "string"}}
        });
        let aliased = json!({"file": "C:\nWhat.txt"});
        let repaired = normalize(&aliased, &schema).expect("alias");
        assert_eq!(repaired.value["path"], "C:\\nWhat.txt");
        assert!(repaired.value.get("file").is_none());

        let direct = json!({"path": "C:\nWhat.txt"});
        assert_eq!(
            normalize(&direct, &schema).expect("direct").value["path"],
            "C:\\nWhat.txt"
        );

        let both = json!({"file": "C:\nWhat.txt", "path": "C:\nWhat.txt"});
        let repaired = normalize(&both, &schema).expect("agree");
        assert_eq!(repaired.value["path"], "C:\\nWhat.txt");
        assert!(repaired.value.get("file").is_none());
    }

    #[test]
    fn else_boolean_runs_when_integer_coercion_does_not_change_the_value() {
        let schema = json!({
            "type": "integer",
            "if": {"type": "string", "pattern": "^a"},
            "else": {"type": "boolean"}
        });
        let repaired = normalize(&json!("true"), &schema).expect("else boolean");
        assert_eq!(repaired.value, true);

        let bound = json!({
            "type": "integer",
            "if": {"type": "string", "pattern": "^a"},
            "else": {"maximum": 100}
        });
        let repaired = normalize(&json!("9"), &bound).expect("coerce wins");
        assert_eq!(repaired.value, 9);
    }

    #[test]
    fn local_ref_resolves_an_array_index() {
        let prefix = json!({
            "$defs": {"tuple": {"prefixItems": [{"type": "integer"}]}},
            "$ref": "#/$defs/tuple/prefixItems/0"
        });
        assert_eq!(normalize(&json!("1"), &prefix).expect("prefix").value, 1);

        let items = json!({
            "$defs": {"tuple": {"items": [{"type": "integer"}]}},
            "$ref": "#/$defs/tuple/items/0"
        });
        assert_eq!(normalize(&json!("4"), &items).expect("items").value, 4);

        let named = json!({
            "$defs": {"num": {"type": "integer"}},
            "$ref": "#/$defs/num"
        });
        assert_eq!(normalize(&json!("5"), &named).expect("object").value, 5);

        let tilde = json!({
            "$defs": {"a/b": {"type": "integer"}},
            "$ref": "#/$defs/a~1b"
        });
        assert_eq!(normalize(&json!("6"), &tilde).expect("tilde").value, 6);

        let percent = json!({
            "$defs": {"a/b": {"type": "integer"}},
            "$ref": "#/$defs/a%2Fb"
        });
        assert_eq!(normalize(&json!("7"), &percent).expect("percent").value, 7);
    }

    #[test]
    fn branching_local_ref_is_not_copied_down_both_sides() {
        let schema = json!({
            "$defs": {
                "node": {
                    "type": "object",
                    "properties": {
                        "left": {"$ref": "#/$defs/node"},
                        "right": {"$ref": "#/$defs/node"},
                        "n": {"type": "integer"}
                    }
                }
            },
            "$ref": "#/$defs/node"
        });
        let expanded = schema::schema_with_local_refs(&schema).expect("inline");
        assert_eq!(expanded["type"], "object");
        assert_eq!(expanded["properties"]["n"]["type"], "integer");
        assert_eq!(expanded["properties"]["left"]["$ref"], "#/$defs/node");
        assert_eq!(expanded["properties"]["right"]["$ref"], "#/$defs/node");
        assert!(expanded["properties"]["left"].get("properties").is_none());
        assert!(expanded["properties"]["right"].get("properties").is_none());

        let value = json!({
            "n": "1",
            "left": {"n": "2", "left": {"n": "4"}},
            "right": {"n": "3"}
        });
        let repaired = normalize(&value, &schema).expect("binary tree");
        assert_eq!(repaired.value["n"], 1);
        assert_eq!(repaired.value["left"]["n"], "2");
        assert_eq!(repaired.value["left"]["left"]["n"], "4");
        assert_eq!(repaired.value["right"]["n"], "3");
    }

    #[test]
    fn single_local_self_ref_keeps_the_back_edge() {
        let schema = json!({
            "$defs": {
                "node": {
                    "type": "object",
                    "properties": {
                        "child": {"$ref": "#/$defs/node"},
                        "n": {"type": "integer"}
                    }
                }
            },
            "$ref": "#/$defs/node"
        });
        let expanded = schema::schema_with_local_refs(&schema).expect("inline");
        assert_eq!(expanded["properties"]["n"]["type"], "integer");
        assert_eq!(expanded["properties"]["child"]["$ref"], "#/$defs/node");
        assert!(expanded.pointer("/properties/child/properties").is_none());

        let repaired = normalize(
            &json!({"n": "1", "child": {"n": "2", "child": {"n": "3"}}}),
            &schema,
        )
        .expect("self ref");
        assert_eq!(repaired.value["n"], 1);
        assert_eq!(repaired.value["child"]["n"], "2");
        assert_eq!(repaired.value["child"]["child"]["n"], "3");
    }

    #[test]
    fn local_ref_inlines_each_acyclic_use() {
        let schema = json!({
            "type": "object",
            "properties": {
                "a": {"$ref": "#/$defs/num"},
                "b": {"$ref": "#/$defs/num"}
            },
            "$defs": {"num": {"type": "integer"}}
        });
        let repaired = normalize(&json!({"a": "1", "b": "2"}), &schema).expect("two refs");
        assert_eq!(repaired.value["a"], 1);
        assert_eq!(repaired.value["b"], 2);
    }

    #[test]
    fn back_edge_keeps_annotation_siblings() {
        let schema = json!({
            "$defs": {
                "node": {
                    "type": "object",
                    "properties": {
                        "child": {
                            "$ref": "#/$defs/node",
                            "default": {"$ref": "#/$defs/leaf"}
                        },
                        "n": {"type": "integer"}
                    }
                },
                "leaf": {"type": "integer"}
            },
            "$ref": "#/$defs/node"
        });
        let expanded = schema::schema_with_local_refs(&schema).expect("inline");
        assert_eq!(expanded["properties"]["child"]["$ref"], "#/$defs/node");
        assert_eq!(
            expanded["properties"]["child"]["default"]["$ref"],
            "#/$defs/leaf"
        );
        assert!(
            expanded["properties"]["child"]["default"]
                .get("type")
                .is_none()
        );
        assert!(expanded["properties"]["child"].get("properties").is_none());

        let repaired = normalize(&json!({"n": "1", "child": {"n": "2"}}), &schema).expect("cycle");
        assert_eq!(repaired.value["n"], 1);
        assert_eq!(repaired.value["child"]["n"], "2");
    }

    #[test]
    fn encoded_ref_spelling_shares_one_expansion_target() {
        let schema = json!({
            "$defs": {
                "node": {
                    "type": "object",
                    "properties": {
                        "child": {
                            "$ref": "#/$defs/%6eode",
                            "default": {"$ref": "#/$defs/leaf"}
                        },
                        "n": {"type": "integer"}
                    }
                },
                "leaf": {"type": "integer"}
            },
            "$ref": "#/$defs/node"
        });
        let expanded = schema::schema_with_local_refs(&schema).expect("inline");
        assert_eq!(expanded["properties"]["child"]["$ref"], "#/$defs/%6eode");
        assert_eq!(
            expanded["properties"]["child"]["default"]["$ref"],
            "#/$defs/leaf"
        );
        assert!(expanded["properties"]["child"].get("properties").is_none());
        assert!(
            expanded["properties"]["child"]["default"]
                .get("type")
                .is_none()
        );

        let repaired = normalize(&json!({"n": "1"}), &schema).expect("encoded cycle");
        assert_eq!(repaired.value["n"], 1);

        let shared = json!({
            "type": "object",
            "properties": {
                "a": {"$ref": "#/$defs/num"},
                "b": {"$ref": "#/$defs/n%75m"}
            },
            "$defs": {"num": {"type": "integer"}}
        });
        let repaired = normalize(&json!({"a": "1", "b": "2"}), &shared).expect("two spellings");
        assert_eq!(repaired.value["a"], 1);
        assert_eq!(repaired.value["b"], 2);
    }

    #[test]
    fn acyclic_ref_fan_out_past_the_clone_cap_is_unfixable() {
        let levels = 6usize;
        let mut defs = serde_json::Map::new();
        defs.insert("leaf".to_string(), json!({"type": "integer"}));
        let mut next = "#/$defs/leaf".to_string();
        for level in (0..levels).rev() {
            let name = format!("n{level}");
            defs.insert(
                name,
                json!({
                    "type": "object",
                    "properties": {
                        "l": {"$ref": next},
                        "r": {"$ref": next}
                    }
                }),
            );
            next = format!("#/$defs/n{level}");
        }
        let schema = json!({"$defs": defs, "$ref": next});
        // Six fan-out-2 hops plus the leaf. Fully expanded this is 127 clones.
        let full_clones = (1usize << (levels + 1)) - 1;
        assert!(
            schema::LOCAL_REF_CLONE_LIMIT < full_clones,
            "the fixture must stay past the cap"
        );
        let err = normalize(&json!({}), &schema).expect_err("fan-out");
        assert!(
            err.to_string()
                .contains("schema ref expansion is too large"),
            "{err}"
        );
    }

    #[test]
    fn blank_input_inlines_a_local_array_ref() {
        let schema = json!({
            "$ref": "#/$defs/items",
            "$defs": {"items": {"type": "array"}}
        });
        let repaired =
            repair_args(&RepairRequest::new("list", "  ", Some(&schema))).expect("blank array");
        assert_eq!(repaired.value, json!([]));
    }

    #[test]
    fn unknown_fence_word_is_not_a_language_tag() {
        assert!(matches!(
            repair_json("```hello {a: 1}```"),
            RepairOutcome::Unfixable(_)
        ));
        match repair_json("```javascript\n{\"a\": 1}\n```") {
            RepairOutcome::Repaired { value, .. } | RepairOutcome::Valid(value) => {
                assert_eq!(value["a"], 1);
            }
            other => panic!("expected JSON, got {other:?}"),
        }
    }

    #[test]
    fn an_escaped_quote_before_the_next_field_stays_in_the_string() {
        match repair_json(r#"{"content":"ends with \", n: "hi"}"#) {
            RepairOutcome::Repaired { value, .. } => {
                assert_eq!(value["content"], "ends with \\");
                assert_eq!(value["n"], "hi");
            }
            other => panic!("bare key -> {other:?}"),
        }

        fn stays_backslash(raw: &str, key: &str) {
            match repair_json(raw) {
                RepairOutcome::Repaired { value, .. } | RepairOutcome::Valid(value) => {
                    let text = value["a"].as_str().expect("string");
                    assert!(text.ends_with('\\'), "{raw} -> {text:?}");
                    assert_eq!(value[key], 1, "{raw} -> {value}");
                }
                other => panic!("{raw} -> {other:?}"),
            }
        }
        stays_backslash(r#"{"a":"ends \","n":1}"#, "n");
        stays_backslash(r#"{"a":"ends \","n1":1}"#, "n1");
        stays_backslash(r#"{"a":"ends \","_n":1}"#, "_n");

        match repair_json(r#"{"a":"x\",","b":1}"#) {
            RepairOutcome::Valid(value) => {
                assert_eq!(value["a"], "x\",");
                assert_eq!(value["b"], 1);
            }
            other => panic!("comma then quote -> {other:?}"),
        }
        let preview = preview_args(r#"{"a":"x\",","b":1}"#);
        assert!(preview.complete, "{preview:?}");
        assert_eq!(preview.value, Some(json!({"a": "x\",", "b": 1})));

        match repair_json(r#"{"a":"pre\"}}"}"#) {
            RepairOutcome::Valid(value) => assert_eq!(value["a"], "pre\"}}"),
            other => panic!("brace ambiguity -> {other:?}"),
        }
        match repair_json(r#"{"k":"ends with \"}"#) {
            RepairOutcome::Repaired { value, .. } | RepairOutcome::Valid(value) => {
                assert_eq!(value["k"], "ends with \\");
            }
            other => panic!("final backslash -> {other:?}"),
        }
        match repair_json(r#"["x\","]"#) {
            RepairOutcome::Valid(value) => assert_eq!(value, json!(["x\","])),
            other => panic!("array -> {other:?}"),
        }
        assert!(
            matches!(
                repair_json(r#"{"a":"C:\",","b":1}"#),
                RepairOutcome::Unfixable(_)
            ),
            "drive prefix"
        );
        match repair_json(r#"{"path":"C:\temp\"}"#) {
            RepairOutcome::Repaired { value, .. } | RepairOutcome::Valid(value) => {
                assert_eq!(value["path"], "C:\\temp\\");
            }
            other => panic!("path -> {other:?}"),
        }
        match repair_json(r#"{"note":"{\"a\":1}"}"#) {
            RepairOutcome::Valid(value) => assert_eq!(value["note"], "{\"a\":1}"),
            other => panic!("embedded object -> {other:?}"),
        }
        match repair_json(r#"{"a":"say \"hi\"","b":1}"#) {
            RepairOutcome::Valid(value) => {
                assert_eq!(value["a"], "say \"hi\"");
                assert_eq!(value["b"], 1);
            }
            other => panic!("quoted hi -> {other:?}"),
        }
        match repair_json(r#"{"a":"x\",}"}"#) {
            RepairOutcome::Valid(value) => assert_eq!(value["a"], "x\",}"),
            other => panic!("comma then brace -> {other:?}"),
        }
        match repair_json(r#"["x\",]"]"#) {
            RepairOutcome::Valid(value) => assert_eq!(value, json!(["x\",]"])),
            other => panic!("comma then bracket -> {other:?}"),
        }
        match repair_json(r#"{"a":"see \", http://example.com/a"}"#) {
            RepairOutcome::Valid(value) => {
                assert_eq!(value["a"], "see \", http://example.com/a");
            }
            other => panic!("url after comma -> {other:?}"),
        }
        match repair_json(r#"{"a":"see \", C:\\temp"}"#) {
            RepairOutcome::Valid(value) => assert_eq!(value["a"], "see \", C:\\temp"),
            other => panic!("drive after comma -> {other:?}"),
        }
        match repair_json("{\"a\":\"ends \\\",\"n\"\t:1}") {
            RepairOutcome::Repaired { value, .. } | RepairOutcome::Valid(value) => {
                assert_eq!(value["a"], "ends \\");
                assert_eq!(value["n"], 1);
            }
            other => panic!("tab before colon -> {other:?}"),
        }
    }

    #[test]
    fn a_string_phrase_keeps_words_after_a_number() {
        let schema = json!({
            "type": "object",
            "properties": {
                "note": {"type": "string"},
                "timeout": {"type": "integer"},
                "extra": {"type": "integer"}
            }
        });
        let repaired = args("{note: 42 pigeons}", &schema);
        assert_eq!(repaired.value["note"], "42 pigeons");
        let repaired = args("{note: true story}", &schema);
        assert_eq!(repaired.value["note"], "true story");
        let repaired = args("{note: -3 items}", &schema);
        assert_eq!(repaired.value["note"], "-3 items");
        let repaired = args("{note: 42, timeout: 3}", &schema);
        assert_eq!(repaired.value["note"], 42);
        assert_eq!(repaired.value["timeout"], 3);
        let repaired = args("{note: 42 , timeout: 3}", &schema);
        assert_eq!(repaired.value["note"], 42);
        assert_eq!(repaired.value["timeout"], 3);
        let repaired = args("{note: 42}", &schema);
        assert_eq!(repaired.value["note"], 42);
        let repaired = args("{note: 42,}", &schema);
        assert_eq!(repaired.value["note"], 42);
        let repaired = args("{note: 42 timeout: 3, extra: 1}", &schema);
        assert_eq!(repaired.value["note"], 42);
        assert_eq!(repaired.value["timeout"], 3);
        assert_eq!(repaired.value["extra"], 1);
        let repaired = args("{note: true}", &schema);
        assert_eq!(repaired.value["note"], true);
        assert!(matches!(
            repair_json("{note: 42 pigeons}"),
            RepairOutcome::Unfixable(_)
        ));
    }

    #[test]
    fn a_bare_0x_without_hex_digits_is_text() {
        let string_schema = json!({
            "type": "object",
            "properties": {
                "command": {"type": "string"},
                "timeout": {"type": "integer"}
            }
        });
        let integer_schema = json!({
            "type": "object",
            "properties": {"command": {"type": "integer"}}
        });
        let repaired = args("{command: 0xZZ}", &string_schema);
        assert_eq!(repaired.value["command"], "0xZZ");
        let repaired = args("{command: 0x}", &string_schema);
        assert_eq!(repaired.value["command"], "0x");
        let repaired = args("{command: 0XZZ}", &string_schema);
        assert_eq!(repaired.value["command"], "0XZZ");
        let repaired = args("{command: 0x, timeout: 3}", &string_schema);
        assert_eq!(repaired.value["command"], "0x");
        assert_eq!(repaired.value["timeout"], 3);
        let repaired = args("{command: 0x,}", &string_schema);
        assert_eq!(repaired.value["command"], "0x");
        let repaired = args("{command: 0x1G}", &string_schema);
        assert_eq!(repaired.value["command"], "0x1G");
        let repaired = args("{command: 0x10}", &string_schema);
        assert_eq!(repaired.value["command"], "0x10");
        let repaired = args("{command: 0x10 go}", &string_schema);
        assert_eq!(repaired.value["command"], "0x10 go");
        let repaired = args("{command: 0x10}", &integer_schema);
        assert_eq!(repaired.value["command"], 16);
        assert!(matches!(
            repair_json("{command: 0x}"),
            RepairOutcome::Unfixable(_)
        ));
    }

    #[test]
    fn a_sibling_allof_survives_an_overlapping_keyword() {
        let schema = json!({
            "$defs": {"Num": {"type": "number", "maximum": 5}},
            "$ref": "#/$defs/Num",
            "allOf": [{"minimum": 0}],
            "maximum": 10
        });
        let expanded = schema::schema_with_local_refs(&schema).expect("inline");
        let branches = expanded
            .get("allOf")
            .and_then(Value::as_array)
            .expect("allOf");
        assert!(
            branches
                .iter()
                .any(|branch| branch.get("minimum") == Some(&json!(0))),
            "{expanded}"
        );
        assert!(
            branches
                .iter()
                .any(|branch| branch.get("maximum") == Some(&json!(5))),
            "{expanded}"
        );
        let err = normalize(&json!("-1"), &schema).expect_err("string -1");
        assert!(matches!(err, RepairError::Ambiguous(_)), "{err}");
        assert!(err.to_string().contains("bounds"), "{err}");
        assert_eq!(normalize(&json!("0"), &schema).expect("0").value, 0);
        assert_eq!(normalize(&json!("3"), &schema).expect("3").value, 3);
        let err = normalize(&json!("8"), &schema).expect_err("8");
        assert!(err.to_string().contains("bounds"), "{err}");
        assert_eq!(
            normalize(&json!(-1), &schema).expect("number -1").value,
            json!(-1)
        );

        let direct = json!({
            "$defs": {"Num": {"type": "number", "maximum": 5}},
            "$ref": "#/$defs/Num",
            "minimum": 0,
            "maximum": 10
        });
        let err = normalize(&json!("-1"), &direct).expect_err("direct minimum");
        assert!(err.to_string().contains("bounds"), "{err}");

        let neighbor = json!({
            "$defs": {"Num": {"type": "number", "maximum": 5}},
            "$dynamicRef": "#/$defs/Num",
            "allOf": [{"minimum": 0, "multipleOf": 2}],
            "maximum": 10
        });
        let err = normalize(&json!("3"), &neighbor).expect_err("multiple");
        assert!(err.to_string().contains("multiple"), "{err}");
        assert_eq!(normalize(&json!("4"), &neighbor).expect("4").value, 4);
        let err = normalize(&json!("-2"), &neighbor).expect_err("negative");
        assert!(err.to_string().contains("bounds"), "{err}");

        let positive = json!({"$dynamicRef": "#positive"});
        assert_eq!(
            normalize(&json!("5"), &positive).expect("anchor").value,
            "5"
        );
        let remote = json!({"$ref": "https://example.com/other.json"});
        let err = normalize(&json!("1"), &remote).expect_err("remote");
        assert_eq!(err.to_string(), "remote ref was not evaluated");
        assert!(!err.to_string().contains("example.com"));
    }

    #[test]
    fn an_email_needs_one_at_sign() {
        let email = json!({"type": "string", "format": "email"});
        for text in ["a@b.co", "A@B.CO"] {
            assert_eq!(normalize(&json!(text), &email).expect(text).value, text);
        }
        for text in [
            "a@b@c.com",
            "a@b.co.",
            "a@.b.co",
            "not-an-email",
            "a@b",
            "@b.co",
        ] {
            let err = normalize(&json!(text), &email).expect_err(text);
            assert!(
                err.to_string().contains("value does not match format"),
                "{text} {err}"
            );
        }
    }

    #[test]
    fn a_quoted_slash_is_not_a_path() {
        for raw in [
            r#"{"a":1} Note: "n/a""#,
            r#"{"a":1} Note: "a\\b""#,
            r#"{"a":1} Note: "/notes.txt""#,
            r#"{"a":1} Note: "hello""#,
            r#"{"a":1} www.example.com"#,
        ] {
            assert!(
                matches!(repair_json(raw), RepairOutcome::Unfixable(_)),
                "{raw}"
            );
        }
        match repair_json(r#"{"a":1} file.txt"#) {
            RepairOutcome::Repaired { value, repairs } => {
                assert_eq!(value["a"], 1);
                assert!(
                    repairs
                        .iter()
                        .any(|item| item.detail == "removed trailing prose"),
                    "{repairs:?}"
                );
            }
            other => panic!("file.txt -> {other:?}"),
        }
        match repair_json(r#"{"path":"a.rs"} C:\src\a.rs"#) {
            RepairOutcome::Repaired { value, repairs } => {
                assert_eq!(value["path"], "a.rs");
                assert!(
                    repairs
                        .iter()
                        .any(|item| item.detail == "removed trailing prose"),
                    "{repairs:?}"
                );
            }
            other => panic!("drive -> {other:?}"),
        }
        for raw in [
            r#"{"a":1} Note: "https://example.com/a""#,
            r#"{"a":1} Note: "//server/share""#,
        ] {
            match repair_json(raw) {
                RepairOutcome::Repaired { value, repairs } => {
                    assert_eq!(value["a"], 1, "{raw} -> {value}");
                    assert!(
                        repairs
                            .iter()
                            .any(|item| item.detail == "removed trailing prose"),
                        "{raw} {repairs:?}"
                    );
                }
                other => panic!("{raw} -> {other:?}"),
            }
        }
    }

    #[test]
    fn a_remote_ref_in_an_annotation_is_not_evaluated() {
        let examples = json!({
            "type": "integer",
            "examples": [{"$ref": "https://review.example/s.json"}]
        });
        assert_eq!(
            normalize(&json!("1"), &examples).expect("examples").value,
            1
        );

        let default_ref = json!({
            "type": "integer",
            "default": {"$dynamicRef": "https://example.com/d.json"}
        });
        assert_eq!(
            normalize(&json!("1"), &default_ref).expect("default").value,
            1
        );

        let properties = json!({
            "type": "object",
            "properties": {"n": {"$ref": "https://example.com/n.json"}}
        });
        let err = normalize(&json!({"n": 1}), &properties).expect_err("properties");
        assert_eq!(err.to_string(), "remote ref was not evaluated");
        assert!(!err.to_string().contains("example.com"));

        let defs = json!({
            "type": "integer",
            "$defs": {"Num": {"$ref": "https://example.com/n.json"}}
        });
        assert_eq!(normalize(&json!("1"), &defs).expect("defs").value, 1);
        let definitions = json!({
            "type": "integer",
            "definitions": {"Num": {"$ref": "https://example.com/n.json"}}
        });
        assert_eq!(
            normalize(&json!("1"), &definitions)
                .expect("definitions")
                .value,
            1
        );

        let remote = json!({"$ref": "https://example.com/other.json"});
        let err = normalize(&json!("1"), &remote).expect_err("remote");
        assert_eq!(err.to_string(), "remote ref was not evaluated");
        assert!(!err.to_string().contains("example.com"));
    }
}
