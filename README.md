# Argmend

Argmend repairs broken tool-call arguments into JSON.

[![CI](https://github.com/argmend/argmend/actions/workflows/ci.yml/badge.svg?event=pull_request)](https://github.com/argmend/argmend/actions/workflows/ci.yml)
[![crates.io](https://img.shields.io/crates/v/argmend?logo=rust)](https://crates.io/crates/argmend)
[![docs.rs](https://img.shields.io/docsrs/argmend?logo=docs.rs)](https://docs.rs/argmend)

[![License: MIT OR Apache-2.0](https://img.shields.io/badge/license-MIT%2FApache--2.0-blue)](./LICENSE)
[![OpenSSF Scorecard](https://api.securityscorecards.dev/projects/github.com/argmend/argmend/badge)](https://securityscorecards.dev/viewer/?uri=github.com/argmend/argmend)
[![OpenSSF Best Practices](https://www.bestpractices.dev/projects/16368/badge)](https://www.bestpractices.dev/projects/16368)
[![FOSSA Status](https://github.com/argmend/argmend/actions/workflows/fossa.yml/badge.svg)](https://github.com/argmend/argmend/actions/workflows/fossa.yml)

## Install

```text
cargo add argmend
```

Rust 1.95 or newer. The crate has no command-line program. Call it from your host.

## Repair one argument string

```rust
use argmend::{repair_json, RepairOutcome};

fn main() {
    match repair_json(r#"{file: "a.rs"}"#) {
        RepairOutcome::Repaired { value, repairs } => {
            println!("{value}");
            println!("{} rewrites", repairs.len());
        }
        RepairOutcome::Valid(value) => println!("{value}"),
        RepairOutcome::Unfixable(reason) | RepairOutcome::Ambiguous(reason) => {
            eprintln!("{reason}");
        }
        other => eprintln!("{other:?}"),
    }
}
```

Keep a wildcard arm on `RepairOutcome`, `RewriteKind`, and `RepairError`. A later release can add a variant. Build `RepairRequest` with `RepairRequest::new`.

That program is [examples/repair.rs](examples/repair.rs). Run it with:

```text
cargo run --example repair
```

### Outcomes

| Variant | Meaning |
| --- | --- |
| `Valid` | The text parsed, and Argmend did not rewrite it. |
| `Repaired` | Argmend rewrote the text, then parsed it. |
| `Unfixable` | Argmend could not produce one JSON value. |
| `Ambiguous` | More than one repair was possible, so none was chosen. |

A Windows path whose backslash was a JSON escape is a `Repaired` result. An unquoted path keeps a `]` that closes a `[` in that path, as in `a[1].txt`. A `]` that does not close one still ends an array. A `{` in that path, and the `}` that closes it, stay in the filename, as in `{notes}.txt`. A `}` that does not close one still ends the object. Two unquoted paths with no comma between them become two strings. A comma stays in the filename until that name has an extension, so `a,b.txt` and `Report, final.txt` are one path. A comma after `.txt` still separates the next value. A semicolon between filename characters stays, so `a;b.txt` is one path. A `#` glued to the next filename character stays in the path, so `report #2.txt` is one value. `# note` after a space is still a comment.

### Numbers and paths

- A newline after a one-letter label, such as `Q:\n` or `Q:\n\n`, stays a newline.
- A number that is the last character, such as `{"a": 12`, stays unfixable.
- The same number followed by a space or a newline is closed.

### Text around the value

`repair_json` leaves text before the value unfixable:

- `Here is the call: {"a": 1}`
- a word before a markdown fence
- a `<tool_call>` tag around the value

A fence that starts the input is unwrapped when the only text after it is empty, a comment, or a sentence. A second JSON value after that fence stays unfixable. Text after one object or array is removed: `{"a": 1}` followed by `Done.` is repaired, and the note is `removed trailing prose`. A one-element array of a string keeps that tail, so `[TODO] fix it` stays unfixable. A hostname such as `www.example.com` stays unfixable. A filename with one dot, such as `file.txt`, is removed. A word with no dot is still removed. `//` after a port stays in the URL. `//` and `/*` inside a `"""` or `'''` triple-quoted string stay. `0x10` inside an unquoted path stays `0x10`. A caret in a filename, such as `a^b.txt`, stays in the path. A bare `0x10` still becomes 16.

`leading_prose` extracts one object or array from a prefix, a word before a fence, or a `<tool_call>` tag. It stays off. `Here {"a":1} {"b":2}` stays unfixable. See [Turning a repair off](#turning-a-repair-off).

## Pass a schema

Pass a tool schema with `repair_args` when you have one. A value nested more than 128 arrays or objects is an error. `repair_args` uses that same limit.

Argmend reads the schema from:

- the object you pass, when that object is already a JSON Schema
- a `parameters` object, when the outer object is not already a JSON Schema (`name`, `description`, and `required` do not make it one)
- OpenAI `function.parameters`
- Anthropic `input_schema`
- MCP `inputSchema`

`required` beside `parameters` is that tool's parameter list. The object under `parameters` is still the schema. A schema that already has `type`, `properties`, or another schema keyword stays that schema, including when it also lists `required`.

`if`, `then`, `not`, and `oneOf` still apply on a `parameters` object, and inside an extracted tool schema. `{"a":"1"}` against an integer property `a` becomes `{"a": 1}`.

A `type: function` object with no parameters object is unfixable. The message is `unrecognized OpenAI tool definition`. Blank input against `{"type":"function","parameters":{"type":"object"}}` is `{}`. The type name `function` is only the tool wrapper.

Any other object is still the schema itself. Blank input becomes `{}`, `[]`, or null, matching the schema type. A string, number, or boolean is not invented.

## Streaming preview

`preview_args` reads an argument while tokens are still arriving. It does not close a truncated value. `repair_json("[1, 2, 3")` stays `Unfixable`. The preview can show `[1, 2, 3]` with `complete: false`. That partial value must not be passed to a tool. `complete` is true only when the text is already one JSON value. A complete value can still keep a Windows path separator that `repair_json` would keep.

```rust
use argmend::preview_args;

fn main() {
    let preview = preview_args("[1, 2, 3");
    if let Some(value) = preview.value {
        println!("complete={} value={value}", preview.complete);
    }
}
```

## Already parsed JSON

`normalize` takes a parsed value and a schema. It does not read the original text. It uses the default repair switches: path, alias, and truncation stay on, and `embedded_json`, `leading_prose`, and `wrap_scalar` stay off.

`normalize_with` is that call plus `RepairOptions`. Set `embedded_json` or `wrap_scalar` there when the value is already JSON.

`{"n": "5"}` with an integer property `n` becomes `{"n": 5}`. The rewrite kind is `NumberString`, the note is `integer string 5`, and the pointer is `/n`.

A string enum folds ASCII case when one distinct spelling matches. The same spelling listed twice is still one spelling. Two spellings that differ only by case stay unchanged. `yes` and `no` become true and false when the schema type is boolean and does not also allow string. `1` and `0` do that only when the type list does not also include `integer` or `number`. A list that includes both boolean and integer turns `"1"` into the integer `1` only when that list does not also allow string. `["string", "boolean", "integer"]` keeps `"1"`. A trailing `s` on an integer token is seconds, so `3s` and `"30s"` become those integers when the schema type is integer and does not also allow string.

## Path names and aliases

These names rename to the one matching path property in the schema: `path`, `file`, `file_path`, `filepath`, `path_name`, and `filename`. Those names match in any ASCII case, so `filePath` renames to the one path property. `filename`, `pathName`, and `file-path` rename to the one path property, same as `filepath`.

`{"file": "a.rs"}` against a `path` string property becomes `{"path": "a.rs"}`. The rewrite kind is `Alias`, and the note is `renamed file to path`.

That rename is refused, and the result is ambiguous, when:

- a schema branch lists that key under `properties`
- a key that matches one `patternProperties` pattern uses that schema. A key that matches none is an ordinary unknown key. The result stays ambiguous when the pattern does not compile, or when the key is also a path alias. An alias key that matches a direct pattern stays ambiguous even when both schemas are `type: string`
- the key matches more than one property

`x-aliases` adds names for one property. A `content` property with `"x-aliases": ["text"]` turns `{"text": "hi"}` into `{"content": "hi"}`. The note is `renamed text to content`. The same three refusals apply. The canonical key wins, and the alias is dropped.

An unquoted `\\?\`, `\\.\`, `//server/`, or `//?/` path is quoted as one string, and `//` without a later slash is still a comment.

## Turning a repair off

`RepairRequest::new` keeps path, alias, and truncation repairs on. `embedded_json`, `leading_prose`, and `wrap_scalar` stay off. Build `RepairOptions::new`, set one field, and pass it to `with_options`. Pass the same options to `repair_json_with`.

```rust
use argmend::{repair_json_with, RepairOptions};

fn main() {
    let mut options = RepairOptions::new();
    options.leading_prose = true;
    let outcome = repair_json_with(r#"Here is the call: {"a": 1}"#, options);
    println!("{outcome:?}");
}
```

| Field | Default | Effect when you change it |
| --- | --- | --- |
| `path_backslashes` | on | `false` leaves a Windows path escape as that JSON escape. A bare key in the same text is still quoted. |
| `aliases` | on | `false` leaves `file` and an `x-aliases` name in place. |
| `truncation` | on | `false` leaves `{"file": "a.rs"` unfixable. A finished `{file: "a.rs"}` still repairs. |
| `embedded_json` | off | `true` parses one JSON string when the schema type is `object` or `array` and `string` is not also allowed. |
| `leading_prose` | off | `true` extracts one object or array after a prefix, a word before a fence, or a `<tool_call>` tag. |
| `wrap_scalar` | off | `true` wraps one string, number, or bool when the schema type is `array` and not also `object`. |

`embedded_json` example: `{"a":"{\"b\":1}"}` against an object property `a` becomes `{"a":{"b":1}}`. The rewrite kind is `JsonString`, and the note is `parsed json object`. A string that is not JSON stays that string. `normalize` keeps this off. `normalize_with` turns it on when that field is set.

`wrap_scalar` example: `"a"` against an array of strings becomes `["a"]`. The item schema still applies, so `"1"` against an array of integers becomes `[1]`. A value that fails the item schema is ambiguous. An array that is already an array stays that array.

## What success does not mean

`Ok` from `repair_args` means Argmend produced JSON. It does not mean the schema accepts that JSON. Validate the value before you run the tool.

A pure local `#/$defs` or `#/definitions` ref is resolved. A local `$dynamicRef` uses the same `#/$defs` and `#/definitions` rule. A remote `$ref` or `$dynamicRef` is an error and is not fetched. A typed string `pattern` on that schema object is an error when the text does not match. `propertyNames.pattern` is checked whether or not the value was rewritten. `propertyNames.format` stays `propertyNames format was not evaluated`, whether or not the object was rewritten. A `contentMediaType` may include parameters after `;`, and those parameters are not evaluated. `format` and the content keywords are checked when the schema type includes `string`, and `int64` is checked on an integer. A value that fails them is an error. A format that this crate does not know stays `format was not evaluated`.

A `pattern` mismatch does not stay in place.

## Contributing

See [CONTRIBUTING.md](CONTRIBUTING.md). The repair passes are in [ARCHITECTURE.md](ARCHITECTURE.md). The plan is [ROADMAP.md](ROADMAP.md). Maintainer rules are [GOVERNANCE.md](GOVERNANCE.md). Security reports go to [SECURITY.md](SECURITY.md). Questions go to [SUPPORT.md](SUPPORT.md).

## License

Licensed under either of

- Apache License, Version 2.0 ([LICENSE-APACHE](LICENSE-APACHE))
- MIT license ([LICENSE](LICENSE))

at your option.
