---
rs/typedef-core: minor
rs/typedef-rs: patch
rs/typecast-module-rs: patch
rs/typecast-binary-layout-rs: patch
rs/typecast-json-rs: patch
rs/typecast-termbase-rs: patch
rs/typecast-core: minor
rs/typecast-json: patch
rs/typecast-stream: patch
ts/@typeport/typecast-core: minor
ts/@typeport/typecast-json: patch
ts/@typeport/typecast-binary: patch
dotnet/Typeport.Typecast.Json: patch
---

JSON writers check enum record keys at the same minor as enum values. Regenerate Rust modules to pick up the key metadata and the fixes for fields that shadow decoder variables and enum members named `Err`. Rust's default JSON writer uses the newest minor.

TypeScript preserves a leading U+FEFF in binary strings, avoids unnecessary UTF-8 copies, rejects out-of-range JSON floats and unpaired surrogates, and requires mandatory fields to be present on the decoded object. `ImportMinorMapping.resolve` now also accepts a mapping directly as a static method. Large newline-delimited records no longer grow byte by byte in Rust, and .NET handles the maximum configured length without overflow.
