---
rs/typeport-cli: minor
rs/typeport-generator-core: minor
rs/typeport-generator-ts: minor
rs/typeport-generator-cs: minor
rs/typeport-generator-rs: minor
rs/typedef-core: minor
rs/typecast-core: minor
rs/typecast-binary: minor
rs/typecast-json: minor
rs/typecast-termbase: minor
rs/duplex-core: minor
ts/@typeport/cli: minor
ts/@typeport/typedef-core: minor
ts/@typeport/typecast-binary: minor
ts/@typeport/typecast-json: minor
ts/@typeport/duplex-core: minor
dotnet/Typeport.Tools: minor
dotnet/Typeport.Typedef.Core: minor
dotnet/Typeport.Typecast.Binary: minor
dotnet/Typeport.Typecast.Json: minor
dotnet/Typeport.Typecast.Termbase: minor
dotnet/Typeport.Duplex.Core: minor
---

`typeport generate` writes TypeScript, C# and Rust from schema and protocol folders, configured by `typeport.toml`; the
runtimes export the marker `GENERATED_CODE_0_1` that generated code requires.
