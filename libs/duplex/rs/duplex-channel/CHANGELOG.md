# duplex-channel

## 1.0.0 · 2026-12-29

### Minor changes

- Use the shared `Channel` for sessions, message handlers, requests, streams and health checks. `duplex-client` and `duplex-provider` create it and add the operations of their role.

  `Channel::send` returns `Overload` when the transport has no capacity. Stream writers wait instead, and `respond_with` waits before it constructs the response. `Channel::drain` waits for the pending writes of the transport.

  The `handler` feature adds `HandlerThread`, which runs blocking handlers on their own thread.

- Stream writers borrow codec metadata. Timed response streams now refresh the deadline for every item in `send_all`. This adds a clock read per item and can reduce bulk throughput, but a slow iterator can no longer extend the deadline after the last item.

- Time spent waiting for response credit is excluded from the handler timeout. Once credit returns, waiting for transport capacity consumes the remaining interval.

- Dropping a blocked send resumes the handler timeout. Clock callbacks can cancel an exchange safely, and expiring one request cannot reject another whose deadline just changed.

- If an exchange ends while an iterator or codec runs, the writer discards the uncommitted item and reports the error. A request can receive a reply as soon as its first frame commits.

- Stream completion and failure values must be `'static`. A rejection missing the violation required by `Invalid` becomes `HandlerFailure`.

- Use `send_all` on request and response writers to send a sequence. Duplex can pack several items into one frame while enforcing credit per item.
