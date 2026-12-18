# Roadmap

## Near term

Fix repair results that a real tool-call string gets wrong. Each fix ships with a test that failed before the change.

Keep the crate a library. There is no command-line program and no hosted service in this plan.

## Later

`1.0` waits until the public contract stops changing. That contract is `repair_json` and `repair_args`, including the cases they refuse: a remote `$ref` and a remote `$dynamicRef`. Known `format` values and the content keywords are checked when the schema type includes `string`. A pure local ref is resolved. A local `$dynamicRef` to `#/$defs` or `#/definitions` is resolved. A typed string pattern mismatch is an error.

## Not planned

A pure local `#/$defs` or `#/definitions` ref is resolved. A local `$dynamicRef` uses the same `#/$defs` and `#/definitions` rule. A remote `$ref` or `$dynamicRef` is an error and is not fetched. A typed string `pattern` on that schema object is an error when the text does not match. `format` and the content keywords are checked when the schema type includes `string`, and `int64` is checked on an integer. A format this crate does not know stays `format was not evaluated`. A successful result stays JSON for the host to validate.
