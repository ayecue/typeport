---
rs/typecast-core: minor
rs/typecast-binary: patch
rs/typeport-generator-rs: patch
ts/@typeport/typecast-binary: minor
ts/@typeport/duplex-core: patch
---

Rust binary writers use `Encode::encode_items` to write lists of bytes, booleans and floating-point values in bulk. The default method encodes each item in order. Rust generation formats modules without cloning their syntax trees.

TypeScript Duplex writes the last slice directly into an independently owned batch using `BinaryWriter.fromPrefix`. Outgoing requests allocate a delivery queue only when stream items need to wait.
