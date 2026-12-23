---
rs/typeport-generator-rs: patch
rs/typedef-rs: patch
rs/typecast-binary-layout-rs: patch
rs/typecast-json-rs: patch
rs/typecast-termbase-rs: patch
rs/duplex-rs: minor
rs/duplex-core: none
rs/duplex-test-support: none
rs/typeport-cli: none
---

Generated Rust passes `cargo clippy -- -D warnings -W clippy::pedantic` without allowances in the crate that includes it. Long numbers have digit separators (`4_294_967_295`, `100_000.25`), impls elide lifetimes they name once, conversions to owned values name `into_owned` instead of a closure, defaults name their type, match branches with the same value are joined, a `bool` map with one value for both is that value, and a field read with a single key or a `bool` source is an `if`. What a schema itself states gets a narrow `#[allow(..., reason = ...)]` on the generated item: a float bound close to a constant such as `f32(-1.5708..=1.5708)` (`clippy::approx_constant`, which denies by default), enum variants named after their enum or sharing a word, structs of more than three `bool` fields, fields named after their struct, optional fields that may be null (`Option<Option<T>>`) and functions with one part per schema item. Generated send and migration methods document their errors. The generated `attach_dispatch` takes the dispatch as `&Rc<T>` instead of `Rc<T>`: callers pass `&Rc::new(dispatch)`.
