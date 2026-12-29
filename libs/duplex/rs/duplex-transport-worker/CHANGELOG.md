# duplex-transport-worker

## 1.0.0 · 2026-12-29

### Minor changes

- Provides the worker transports that the client and provider worker drivers share. Enable `local` for two transports on one thread, `port` for native ports, `web` for `postMessage` ports, `worker` for WebAssembly worker startup, and `host` or `child` for child processes. No feature is enabled by default.
