# duplex-provider-driver-worker

## 1.0.0 · 2026-12-29

### Minor changes

- `ProviderWorker` attaches Duplex providers to native ports with `prepare_port` and to browser or Node message ports with `prepare_message_port`. `ProviderProcess` does the same for child processes. Either side of a port or process can be the provider.

  Enable the feature of the transport in use: `local`, `port`, `web`, `worker`, `host` or `child`. No feature is enabled by default.
