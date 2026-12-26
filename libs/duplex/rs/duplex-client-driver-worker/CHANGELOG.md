# duplex-client-driver-worker

## 1.0.0 · 2026-12-25

### Minor changes

- `ClientWorker` attaches Duplex clients to native ports with `prepare_port` and to browser or Node message ports with `prepare_message_port`. `ClientProcess` does the same for child processes. Either side of a port or process can be the client.

  Enable the feature of the transport in use: `local`, `port`, `web`, `worker`, `host` or `child`. No feature is enabled by default.
