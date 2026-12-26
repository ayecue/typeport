# duplex-transport

## 1.0.0 · 2026-12-25

### Minor changes

- Use `Transport` and the `Driver` contract independently of channels. The transport handles framing, route registration, scheduling and bounded writes across all routes. Call `Transport.prepare`, attach the initial endpoints to `owner.transport`, then call `owner.start()` to enable input.
