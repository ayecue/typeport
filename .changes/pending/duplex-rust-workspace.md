---
rs/duplex-protocol: none
rs/duplex-scheduler: none
rs/typeport-generator-core: none
rs/typeport-generator-greyscript: none
rs/typeport-generator-rs: none
rs/typecast-binary-cs: none
rs/typecast-binary-layout-cs: none
rs/typecast-binary-layout-rs: none
rs/typecast-cs: none
rs/typecast-json-cs: none
rs/typecast-json-rs: none
rs/typecast-module-rs: none
rs/typecast-rs: none
rs/typecast-termbase: none
rs/typecast-termbase-cs: none
rs/typecast-termbase-greyscript: none
rs/typecast-termbase-rs: none
rs/typedef-rs: none
---

Update the Rust workspace lockfile for the Duplex crate split. `RustBinaryCodecModule` in `typecast-module-rs` generates a standalone binary codec for wire types defined in a separate module. `RsGenerator::generate_binary_codec` in `typeport-generator-rs` writes it as a file, and `StandaloneBinaryCodec` in `typecast-binary-layout-rs` provides its items.
