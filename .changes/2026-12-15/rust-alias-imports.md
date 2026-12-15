---
rs/typedef-rs: patch
rs/typecast-binary-layout-rs: patch
rs/typeport-generator-rs: patch
rs/duplex-test-support: none
ts/@typeport/duplex-core: none
---

The Rust generator no longer fails on a protocol or schema that imports a schema under an alias (`use releases as setup;`) and uses one of its unions or structs with text or lists, such as `union ReleaseTag { Latest, Exact { name: string } }`, in a field, an optional field or a list. It failed with "`Setup.ReleaseTagRef` is not a valid Ident"; the borrowed `ReleaseTagRef` type now has the path of the imported schema's module.
