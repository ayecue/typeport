# duplex-transport-websocket

## 1.0.0 · 2026-12-25

### Minor changes

- Share binary message checks, payload limits, write readiness and shutdown through `WebSocketDriver`. Browser sockets report buffered bytes without tracking individual write completions.
