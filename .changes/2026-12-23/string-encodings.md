---
rs/typeport-cli: minor
rs/typeport-generator-cs: minor
rs/typeport-generator-ts: minor
rs/typeport-generator-rs: minor
rs/typedef-schema-definition: minor
rs/typedef-schema: minor
rs/typedef-schema-history: minor
rs/typedef-cs: minor
rs/typedef-rs: minor
rs/typedef-ts: minor
rs/typecast-binary-layout: minor
rs/typecast-binary-layout-cs: minor
rs/typecast-binary-layout-rs: minor
rs/typecast-binary-layout-ts: minor
rs/typecast-binary-cs: minor
rs/typecast-binary-rs: minor
rs/typecast-binary-ts: minor
rs/typecast-core: minor
rs/typecast-binary: minor
rs/typecast-rs: minor
rs/typecast-json-cs: patch
rs/typecast-json-ts: patch
rs/typecast-termbase-cs: patch
rs/typecast-termbase-greyscript: patch
rs/typecast-termbase-layout: patch
rs/duplex-protocol: minor
rs/duplex-rs: minor
rs/duplex-ts: minor
rs/duplex-cs: minor
rs/duplex-core: minor
ts/@typeport/typecast-binary: minor
dotnet/Typeport.Typecast.Binary: minor
---

Select `string<utf16le>` for UTF-16LE binary fields and Duplex payloads. `string` and `string<utf8>` retain the existing UTF-8 layout and fingerprints. Switching encodings requires a new schema or protocol major. String constraints still count UTF-8 bytes. Rust generator extensions matching `TypeRef::String` or `TypeShape::String` now receive the encoding before the requirements.
