# duplex-provider-driver-worker

## 1.0.0 · 2026-12-25

### Minor changes

- Use `ProviderWorkerDriver.adopt` for an existing message port or `ProviderWorkerDriver.connect` to create provider channels with a worker. The Node `./process` entry point also requires `@typeport/duplex-transport-stream`.
