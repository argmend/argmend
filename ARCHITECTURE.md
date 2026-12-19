# Architecture

Argmend turns broken tool-call text into one JSON value.

`repair_json` runs the syntax passes in [src/syntax.rs](src/syntax.rs), then parses the result. A Windows path backslash is kept when the text is a drive path, including a path inside a sentence. If more than one repair is possible, the result is `Ambiguous` and nothing is chosen. If no single JSON value can be produced, the result is `Unfixable`.

`repair_args` does that work and then checks the value against the tool schema in [src/schema.rs](src/schema.rs). The schema can fill a blank value with `{}`, `[]`, or null when that is the declared type. It does not invent a string, number, or boolean. A pure local `#/$defs` or `#/definitions` ref is resolved. A local `$dynamicRef` uses the same `#/$defs` and `#/definitions` rule. A remote `$ref` or `$dynamicRef` is an error and is not fetched. A typed string `pattern` on that schema object is an error when the text does not match. `format` and the content keywords are checked when the schema type includes `string`, and `int64` is checked on an integer. A format this crate does not know stays `format was not evaluated`. The typed phrase pass and the integer `s` suffix use the unwrapped OpenAI, Anthropic, MCP, or bare `parameters` object, after local refs are inlined.

The host still validates the JSON before it runs the tool.
