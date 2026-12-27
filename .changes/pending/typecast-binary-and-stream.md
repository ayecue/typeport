---
rs/typecast-core: none
rs/typecast-binary: none
rs/typecast-binary-rs: none
rs/typecast-binary-layout-rs: none
rs/typecast-json: none
rs/typecast-stream: none
rs/typeport-generator-cs: none
rs/typeport-generator-ts: none
ts/@typeport/typecast-stream: none
dotnet/Typeport.Typecast.Core: none
dotnet/Typeport.Typecast.Core.Sources: none
dotnet/Typeport.Typecast.Stream: none
dotnet/Typeport.Typecast.Stream.Sources: none
---

Generated Rust binary codecs append directly to the output buffer. They require the 1.0 runtime markers. The runtime still accepts modules generated for 0.1 and 0.6.

C# and TypeScript schema generation rejects unsupported binary encoding revisions when `binary` is selected.

In .NET, `default(ImportMinorMapping)` and `new ImportMinorMapping()` preserve the requested minor.

Use Rust `RecordStream::unread_bytes()`, TypeScript `RecordStream.isEmpty` or .NET `RecordStream.UnreadBytes` to detect truncated input at EOF. TypeScript and .NET chunk buffers grow as bytes arrive. .NET also accepts `ReadOnlySpan<byte>` chunks and limits processing through `IRecordQuota`.
