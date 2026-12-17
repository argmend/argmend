# Roadmap

## Near term

Fix repair results that a real tool-call string gets wrong. Each fix ships with a test that failed before the change.

Keep the crate a library. There is no command-line program and no hosted service in this plan.

## Later

`1.0` waits until the public contract stops changing. That contract is `repair_json` and `repair_args`, including the cases they refuse: a remote `$ref`, `$dynamicRef`, `format`, and the content keywords. A pure local ref is resolved. A typed string pattern mismatch is an error.

## Not planned

A pure local `#/$defs` or `#/definitions` ref is resolved. Any other `$ref`, and `$dynamicRef`, are not. A typed string `pattern` on that schema object is an error when the text does not match. `format` and the content keywords are not evaluated. A successful result stays JSON for the host to validate.
