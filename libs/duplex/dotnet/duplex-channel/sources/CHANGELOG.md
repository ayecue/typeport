# Typeport.Duplex.Channel.Sources

## 1.0.0 · 2026-12-29

### Minor changes

- The `Typeport.Duplex.Channel.Sources` package provides `Typeport.Duplex.DuplexChannel` for both roles. It manages sessions, dispatch, health checks and exchanges. Use `CallResult<T, TFailure>` for declared failures and `IDownload`, `IUpload` or `IDuplexCall` for streams.

- Use `RespondWith` to wait for capacity before building a response. Custom `IPayloadCodec` implementations write into private storage. The channel reuses codec operations across stream items and avoids a callback allocation per item.

- Time spent waiting for response credit is excluded from the handler timeout. Once credit returns, waiting for transport capacity consumes the remaining interval.

- A rejection without the violation required by `Invalid` becomes `HandlerFailure`. A rejection that cannot fit the frame limit or exceeds the limit of 16,384 deferred rejections closes the affected channel with `Overload`.

- Use `WriteAllAsync` on request and response writers to send a sequence. Duplex can pack several items into one frame while enforcing credit per item.
