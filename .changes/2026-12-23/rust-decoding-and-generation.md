---
rs/typecast-core: minor
rs/typecast-binary: patch
rs/typedef-schema: patch
rs/typeport-generator-rs: patch
---

Rust binary readers decode fixed-width primitive lists in bulk. `Decode` and `BorrowDecode` provide default methods for consecutive items so existing codecs keep their scalar behavior.

Schema history replay and version comparison index item paths and declaration names. The Rust generator avoids cloning function bodies when checking their formatted length.
