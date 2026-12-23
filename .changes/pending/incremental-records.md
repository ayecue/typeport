---
ts/@typeport/typecast-core: minor
ts/@typeport/typecast-json: patch
ts/@typeport/typecast-stream: patch
dotnet/Typeport.Typecast.Core: minor
dotnet/Typeport.Typecast.Json: patch
dotnet/Typeport.Typecast.Stream: patch
---

TypeScript and .NET stream readers resume newline searches at the first unread chunk of an incomplete JSON record. Custom envelopes can opt in through `resumeRecord` or `IResumableEnvelope`.
