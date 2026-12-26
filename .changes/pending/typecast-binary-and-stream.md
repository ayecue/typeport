---
rs/typecast-core: none
rs/typecast-binary: none
rs/typecast-binary-rs: none
rs/typecast-binary-layout-rs: none
rs/typecast-json: none
rs/typecast-stream: none
ts/@typeport/typecast-stream: none
dotnet/Typeport.Typecast.Stream: none
dotnet/Typeport.Typecast.Stream.Sources: none
---

**Rust binary append encoding:** Add scoped append encoding (`Append`, `BinaryOutput`, `Encode::encode_append`, and `BinaryWriter::append` / `start_append`) in `typecast-core` and `typecast-binary`, and update `typecast-binary-rs` and `typecast-binary-layout-rs` so generated Rust binary codecs write directly into output buffers without per-item intermediate writers. Generated Rust binary modules now reference `GENERATED_CODE_1_0` on `typecast-core` and `typecast-binary`, while both crates retain their `0.1` and `0.6` markers for earlier generated modules.

**Record boundaries:** Rust `RecordStream::unread_bytes()` and TypeScript `RecordStream.isEmpty` let stream drivers distinguish clean EOF from a truncated record.

**TypeScript and .NET stream memory bounds:** `ChunkAssembler` in `@typeport/typecast-stream` and `Typeport.Typecast.Stream` (and `.Sources`) now grows its buffer geometrically in proportion to received bytes instead of allocating the announced record limit on the first chunk. .NET `ChunkAssembler` adds an `Add` overload that copies a chunk from a `ReadOnlySpan<byte>`. .NET `RecordStream` adds `IRecordQuota`-gated `Process`, exposes `UnreadBytes`, and reclaims excess read buffers above 256 KiB once unread bytes fit in the initial buffer.
