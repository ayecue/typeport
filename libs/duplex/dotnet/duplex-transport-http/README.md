# Typeport.Duplex.Transport.Http

`Typeport.Duplex.IO.Http` contains the portable HTTP wire codecs for `netstandard2.1`.
Choose `Typeport.Duplex.Client.Driver.Http` for `HttpClient` or
`Typeport.Duplex.Provider.Driver.Http` to serve requests.

| `HttpMode` | Transport flavour | GET route | Response |
| --- | --- | --- | --- |
| `LongPoll` | `http` | base path | Binary records, also on POST |
| `Events` | `sse` | base path + `/events` | UTF-8 server-sent events |
| `Stream` | `http_stream` | base path + `/stream` | Binary records and zero-byte heartbeats |

Both ends must select the same mode. All modes POST binary records at the base path.
`Headers.ParseCursor` returns a nullable `ulong`: a missing or invalid cursor starts at zero
without acknowledging records. `Records.GetCapacity` includes the envelope overhead when
calculating the largest batch that fits the remaining bytes.

For a downstream response, feed each HTTP chunk to one `SequenceReader` or `EventReader`.
Consume its `Read` enumeration before reusing the input buffer. Suspension between yielded
batches preserves the unread tail. Call `Finish()` at EOF to detect truncation.

`Typeport.Duplex.Transport.Http.Sources` contains the same library as C# sources, for projects that
compile it into their own assembly, such as Unity plugins.
