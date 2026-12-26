# duplex-provider-driver-worker

Runs Duplex providers over worker transports. `ProviderWorker` permits only provider channels; attaching a
client to its transport fails to compile. The worker's location doesn't matter: either side of a port can
be the provider.

```rust
let prepared = ProviderWorker::prepare_port(port, TransportOptions::default());
// Register channels on prepared.transport() here.
let transport = prepared.start()?;
```

| Feature | Adds |
|---|---|
| `local` | `MemoryPair` for two ends on one thread |
| `port` | `ProviderWorker::prepare_port` for native ports, on a Tokio `LocalSet` |
| `web` | `ProviderWorker::prepare_message_port` for browser and Node message ports |
| `worker` | `WorkerHost` and `WorkerBootstrap` for WebAssembly workers |
| `security` | `TransportSetup::with_security` |

To run both roles on one port, pass `Mixed::new(ClientWorker, ProviderWorker)` to the adapter instead.
See `duplex-transport-worker` for the startup sequence and the ownership of transferred ports.
