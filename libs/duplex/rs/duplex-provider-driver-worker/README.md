# duplex-provider-driver-worker

Enable `port` for native ports. On a Tokio `LocalSet`, install handlers before starting the transport and keep the listening channel alive:

```rust
let owner = ProviderWorker::prepare_port(port, TransportOptions::default());
let provider = Provider::<Calculator, _>::new(owner.transport(), ChannelOptions::default());
provider.handle(|add: Add, response, _| { response.respond(add.a + add.b); });
let calculator = provider.listen()?;
let transport = owner.start()?;
```

`ProviderWorker` permits provider channels on the host or in the worker. For an existing Wasm port use `ProviderWorker::prepare_message_port` with `web`. For transferred ports enable `worker` and [claim them during setup](https://github.com/ayecue/typeport/blob/main/libs/duplex/rs/duplex-transport-worker/README.md#worker-startup).
