# duplex-transport-worker

Shared worker transports for the Duplex role drivers. Applications normally depend on
`duplex-client-driver-worker` or `duplex-provider-driver-worker`, which supply the attachment that
limits a transport to its role.

| Feature | Adapter | Transport name |
|---|---|---|
| `local` | `MemoryPair` and `MemoryDriver`: two ends on one thread | `memory` |
| `port` | `PortDriver`: native ports, on a Tokio `LocalSet` | `port` |
| `web` | `PostMessageDriver`: browser and Node message ports | `worker` |
| `worker` | `WorkerHost`, `WorkerBootstrap` and `WorkerScope`: startup of a WebAssembly worker | `worker` |
| `security` | Secured transports through `TransportSetup::with_security` | |

Drivers do no I/O until `PreparedTransport::start`. Register channels on `PreparedTransport::transport`
first. Each adapter holds one outgoing batch. It becomes writable again when the other side has taken
that batch, and paused reads leave the next batch with its sender.

## Worker startup

The host transfers a `Uint32Array` of channel IDs, the main port and one port per ID. In the worker,
`WorkerBootstrap::accept` takes one bootstrap and `WorkerBootstrap::listen` takes any number. Install
either during module initialization. The setup callback claims every port with an attachment and
registers its channels:

```rust
let scope = WorkerBootstrap::accept(|ports| {
    let main = ports.claim_main(ProviderWorker, TransportOptions::default())?;
    let dedicated = ports.claim_channel(7, ClientWorker, TransportOptions::default())?;

    Ok::<_, ClaimError>((listen(&main), connect(&dedicated)))
})
.await?;
```

Ports start after the callback returns. An invalid channel list, a failed callback, an unclaimed port or
a failed start ends every transport and closes every port of that bootstrap. Dropping the scope does the
same.

If `WorkerHost::connect` fails before or during the transfer, the channel ports remain with the caller.

## Browser tests

The tests need Node and the `wasm-bindgen` CLI version from `Cargo.lock`:

```sh
CARGO_TARGET_WASM32_UNKNOWN_UNKNOWN_RUNNER="node tests/support/web/run.mjs" \
  cargo test -p duplex-transport-worker --target wasm32-unknown-unknown --features worker,security --test main
```
