# Typeport.Duplex.Transport.Http

Both peers must select the same `HttpMode` from `Typeport.Duplex.IO.Http`. All modes POST binary records to the base path.

| Mode | GET path | Response |
| --- | --- | --- |
| `LongPoll` | Base path | Binary records on GET and POST |
| `Events` | Append `/events` | UTF-8 server-sent events |
| `Stream` | Append `/stream` | Binary records with zero-length heartbeats |

Use one `EventReader` per event response or `SequenceReader` per binary response. Enable `allowHeartbeat` only for `Stream`. Enumerate `Read(chunk, count)` fully before reusing the buffer. Call `Finish()` at EOF to detect truncation.

Only the peer's [receive cursor](https://github.com/ayecue/typeport/blob/main/docs/duplex-flow-control.md#http-receive-cursor) frees replay space. `Headers.ParseCursor` returns `null` for missing or invalid values, acknowledging nothing.
