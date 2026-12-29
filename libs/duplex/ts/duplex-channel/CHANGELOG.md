# duplex-channel

## 1.0.0 · 2026-12-29

### Minor changes

- Share session management, health checks, message dispatch, exchanges and stream credit across client and provider channels. Both roles can receive requests and send responses on the same connection.

- Import `RouteContext`, `IncomingStream`, `ResponseStream`, `StreamWriter` and `ResponseWriter` with `import type`. Use `state.kind === ConnectionStateKind.Active` to narrow connection state. The state interfaces no longer have constructors.

- Use `sendPrompt` for prompt delivery and `context.respondWith` to wait for capacity before constructing a result. The channel rechecks the exchange after capacity and codec callbacks. Response writes waiting for credit no longer keep scheduling timeout checks.

- A handler’s `ChannelError.createInvalid` preserves its violation. An `Invalid` rejection missing the required violation becomes `HandlerFailure`.

- Use `sendAll` on request and response writers to send a sequence. Duplex can pack several items into one frame while enforcing credit per item.
