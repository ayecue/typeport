---
rs/typedef-schema-definition: none
rs/typedef-schema-history: none
rs/typedef-cs: none
rs/typedef-rs: none
rs/typeport-generator-cs: none
rs/typecast-json-cs: none
rs/typecast-binary-layout-rs: none
dotnet/Typeport.Typedef.Core: none
dotnet/Typeport.Typedef.Core.Sources: none
dotnet/Typeport.Tools: none
---

Schema parsing tracks source positions incrementally. Validation and Rust code generation reuse analysis of shared and recursive types, reducing generation time for large schemas.

New schema majors use binary encoding revision 1. The Rust history reader indexes declaration metadata by path.

Generated C# migrations report conversion failures through `MigrationException`. MSBuild accepts schemas and protocols with and without `Migrations` in the same project.

Generated C# literals preserve the declared type of `u8`, `i8`, `u16`, and `i16` values. This fixes compilation of JSON readers with narrow integer defaults. Tag values of these types now box as `byte`, `sbyte`, `ushort`, and `short`, respectively.
