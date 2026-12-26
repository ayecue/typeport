# duplex-client-driver-worker

Runs Duplex clients over worker transports. `ClientWorker` permits only client channels; attaching a
provider to its transport fails to compile. The worker's location doesn't matter: either side of a port can
be the client.

```rust
let prepared = ClientWorker::prepare_port(port, TransportOptions::default());
// Register channels on prepared.transport() here.
let transport = prepared.start()?;
```

| Feature | Adds |
|---|---|
| `local` | `MemoryPair` for two ends on one thread |
| `port` | `ClientWorker::prepare_port` for native ports, on a Tokio `LocalSet` |
| `web` | `ClientWorker::prepare_message_port` for browser and Node message ports |
| `worker` | `WorkerHost` and `WorkerBootstrap` for WebAssembly workers |
| `security` | `TransportSetup::with_security` |

To run both roles on one port, pass `Mixed::new(ClientWorker, ProviderWorker)` to the adapter instead.
See `duplex-transport-worker` for the startup sequence and the ownership of transferred ports.
