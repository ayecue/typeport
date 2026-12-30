---
rs/typedef-schema: patch
rs/typedef-rs: patch
rs/typedef-ts: patch
rs/typedef-cs: patch
rs/typecast-json-cs: patch
rs/typecast-binary-layout-cs: patch
rs/duplex-protocol: patch
rs/duplex-ts: patch
rs/duplex-cs: patch
rs/typeport-cli: patch
rs/typeport-generator-core: patch
rs/typeport-generator-rs: patch
rs/typeport-generator-ts: patch
rs/typeport-generator-cs: patch
ts/@typeport/typecast-binary: none
ts/@typeport/typecast-json: none
---

Fix generated protocol migrations that move fields into or out of a flattened struct. Rust migrations with text or lists didn't compile, and TypeScript and C# migrations left out the flattened fields. Rust migrations no longer trigger the Clippy lints `needless_question_mark`, `redundant_field_names` and `ptr_arg`.

A `manual field` rule on a flattened struct now works in every language. Rust migrations ignored the result of the method you implement, and TypeScript and C# migrations had no method. If your schema has such a rule, its TypeScript or C# migration has a new abstract method to implement.

C# migrations that convert several optional or nullable fields of one message, struct or variant now compile.

C# code for a field filled with `map` from a `bool` now compiles, in migrations and in the JSON and binary codecs.

`typeport generate` now reports a protocol version of encoding revision 0 as an error instead of panicking.
