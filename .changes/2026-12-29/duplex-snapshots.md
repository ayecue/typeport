---
rs/typeport-cli: minor
rs/duplex-protocol: minor
rs/duplex-rs: minor
rs/duplex-ts: minor
rs/duplex-cs: minor
rs/duplex-core: minor
ts/@typeport/duplex-core: minor
dotnet/Typeport.Duplex.Core: minor
---

Declare `snapshot by entity_id` on a notification to enable replacement of pending updates by a required `u32` field. Rust, TypeScript and C# bindings read the key from the message and require the Duplex 1.0 runtime contract. Changing an existing message's snapshot declaration requires a new protocol major. Ordinary sends remain ordered.

Regenerate snapshot bindings with the 1.0 generator. Rust and TypeScript check `GENERATED_CODE_1_0` on both core and the selected role. C# checks `GeneratedCode_1_0Attribute` and either `GeneratedClientCode_1_0Attribute` or `GeneratedProviderCode_1_0Attribute`.
