# Roadmap

## Near term

Fix repair results that a real tool-call string gets wrong. Each fix ships with a test that failed before the change.

Keep the crate a library. There is no command-line program and no hosted service in this plan.

## Later

`1.0` waits until the public contract stops changing. That contract is `repair_json` and `repair_args`, including the cases they refuse: a remote `$ref` and a remote `$dynamicRef`. Known `format` values and the content keywords are checked when the schema type includes `string`. A pure local ref is resolved. A local `$dynamicRef` to `#/$defs` or `#/definitions` is resolved. A typed string pattern mismatch is an error.

## Closed contract

A bug is a result that contradicts one of these sentences or the `repair_json` and `repair_args` docs. A request to replace one of them is an amendment. A consume pass may open an issue only when a test in `tests/closed_contract.rs` is red. `Unfixable`, `Ambiguous`, `format was not evaluated`, and `contentMediaType was not evaluated` are successes when a sentence here says so.

- `Ok` from `repair_args` and from `normalize` means this crate produced JSON. It does not mean the schema accepts that JSON. A value that already fails `required`, `minimum`, `maximum`, `exclusiveMinimum`, `exclusiveMaximum`, `multipleOf`, `minLength`, `maxLength`, `minItems`, `maxItems`, `uniqueItems`, `contains`, or `dependentRequired` stays in place when nothing was rewritten. A string `"1"` that this pass rewrites to an integer is still checked against those keywords.
- A format this crate does not know stays `format was not evaluated`. On a string, the names this crate checks are `email` and `ipv4`. `int64` is checked on an integer. `int64` on a string stays `format was not evaluated`.
- `email` accepts `a@b.co`, `A@B.CO`, and `a@b..co`. It rejects `not-an-email`, `a@b.co.`, `a@.b.co`, and `a@b`. An empty domain label is not a separate check.
- `base64` and `base64url` reject whitespace. `YQ==` stays accepted. `!!!` is `value does not match contentEncoding`.
- `yes` and `no` become true and false when the type is boolean and does not also allow string. `1` and `0` do that only when the type list does not also include `integer` or `number`. A list that includes both boolean and integer turns `"1"` into the integer `1` only when that list does not also allow string. `["string","boolean","integer"]` keeps `"1"`. `"yes"` against `["boolean","integer"]` is `true`. The boolean words are `true`, `false`, `yes`, `no`, `1`, and `0`. `on`, `off`, and `enabled` stay strings on a boolean type, on `["boolean","integer"]`, and on `["string","boolean","integer"]`.
- A string enum folds ASCII case when one distinct spelling matches, and only when the type includes string and does not also include number, integer, or boolean. The same spelling listed twice is still one spelling. Two spellings that differ only by case stay unchanged. `_` and `-` are not folded. `in_progress` against `["inProgress"]` stays `in_progress`. `Add` against enum `["add"]` and type `["string","integer"]` stays `Add`.
- A trailing `s` glued to the digits is seconds when the type is integer and does not also allow string. That is `repair_args` of `{timeout: 30s}` and `normalize` of `"30s"` against integer. `"30s"` against `["integer","string"]` stays `"30s"`. A unit word is not seconds. `repair_args` of `{timeout: 30 seconds}`, `{timeout: 2 minutes}`, `{timeout: 3sec}`, `{timeout: 3m}`, and `{timeout: 3S}` stays an error.
- An extra `}` or `]` stays unfixable. One extra closer and two extra closers are that same rule. `repair_json` of `{"a":1}}` is `Unfixable`, and the reason starts with `parse failed after all repairs:` and contains `trailing characters`.
- A `<tool_call>` tag around the value stays unfixable. `<invoke>` and `<function_calls>` are not read. A bare `<parameter>` list is still read. The first `</parameter>` ends the body. A `>` inside the body does not end the tag. A `>` inside a quoted attribute does not end the tag.
- One trailing path after a finished object is removed, including a relative path, a root path, a UNC path, a drive path, and a filename with one dot. In that list, a root path is a token that starts with `\`, such as `\notes.txt`. `/notes.txt`, quoted or bare, is not that path. `www.example.com` is not that path. `file.txt` is removed.
- A line of `key: value` pairs with no braces is not an object this crate repairs.
- `1.0` on an integer property is an integer. `1.5` and `10.5` are left unchanged.
- `patternProperties` is applied only inside the object walk that already runs because `properties` is present, unknown keys are denied, or `additionalProperties` is a schema. A schema that is only `patternProperties` does not start that walk.
- A remote `$ref` or `$dynamicRef` is `remote ref was not evaluated` and is not fetched. The message does not contain the URL.
- `embedded_json`, `leading_prose`, and `wrap_scalar` stay off unless the caller sets them.

## Not planned

A pure local `#/$defs` or `#/definitions` ref is resolved. A local `$dynamicRef` uses the same `#/$defs` and `#/definitions` rule. A remote `$ref` or `$dynamicRef` is an error and is not fetched. A typed string `pattern` on that schema object is an error when the text does not match. `format` and the content keywords are checked when the schema type includes `string`, and `int64` is checked on an integer. A format this crate does not know stays `format was not evaluated`. A successful result stays JSON for the host to validate.
