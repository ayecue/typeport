---
rs/duplex-core: patch
ts/@typeport/duplex-core: patch
dotnet/Typeport.Duplex.Core: patch
---

An incomplete notification no longer causes a scan of all waiting work for every new message. Fragments from other connections and repeated handshakes no longer interfere with reassembly. Oversized duplicate requests cannot reject the original pending request.

In Rust and TypeScript, oversized final responses now release the pending request slot. TypeScript also drains deferred stream credit without repeatedly scanning removed grants.

TypeScript and .NET discard queued notifications from an earlier session even when the connection id is reused. In .NET, an old request can no longer consume a new session's pending exchange id.
