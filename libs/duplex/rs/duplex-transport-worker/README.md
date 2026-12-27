# duplex-transport-worker

Choose features on the [client](https://github.com/ayecue/typeport/blob/main/libs/duplex/rs/duplex-client-driver-worker/README.md) or [provider](https://github.com/ayecue/typeport/blob/main/libs/duplex/rs/duplex-provider-driver-worker/README.md) driver:

| Feature         | Use                                                                                                             |
| --------------- | --------------------------------------------------------------------------------------------------------------- |
| `local`         | `MemoryPair` on one thread                                                                                      |
| `port`          | Native `PortDriver` on a Tokio `LocalSet`                                                                       |
| `web`           | Wasm `PostMessageDriver` for browser or Node ports                                                              |
| `worker`        | `web` plus host and worker startup                                                                              |
| `host`, `child` | [Launch or serve a process](https://github.com/ayecue/typeport/blob/main/libs/duplex/README.md#driver-features) |
| `security`      | `TransportSetup::with_security`                                                                                 |

For both roles use `ClientProviderPair::new(ClientWorker, ProviderWorker)` as the attachment. Register channels before `start()`. Each port accepts one outgoing batch at a time. Pausing reads leaves the next batch with the sender.

## Worker startup

`WorkerHost::connect` transfers the main port and one port per unique channel ID. If transfer fails, the caller retains the channel ports. Keep the host alive; dropping it disconnects the transport and leaves the worker running.

At module initialization install `WorkerBootstrap::accept` for one host or `listen` for multiple hosts. Claim every port synchronously and return the channel handles:

```rust
let scope = WorkerBootstrap::accept(|ports| {
    let main = ports.claim_main(ProviderWorker, TransportOptions::default())?;
    let other = ports.claim_channel(7, ClientWorker, TransportOptions::default())?;
    Ok::<_, ClaimError>((listen(&main), connect(&other)))
}).await?;
```

I/O starts when setup returns. Invalid IDs, missed claims, setup or startup errors, and dropping `scope` close all ports and transports for that host.

## Wasm tests

Use Node and the `wasm-bindgen` CLI version in `Cargo.lock`:

```sh
CARGO_TARGET_WASM32_UNKNOWN_UNKNOWN_RUNNER="node tests/support/web/run.mjs" \
  cargo test -p duplex-transport-worker --target wasm32-unknown-unknown --features worker,security --test main
```
