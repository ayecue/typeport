# duplex-client-driver-worker

Either end of a port can initiate a connection. Enable `port` and run the native client on a Tokio `LocalSet`:

```rust
let owner = ClientWorker::prepare_port(port, TransportOptions::default());
let user = Client::<User, _>::new(owner.transport(), ChannelOptions::default()).connect()?;
let transport = owner.start()?;
```

`ClientWorker` accepts only client channels. On Wasm, enable `web` and call `ClientWorker::prepare_message_port(target, options)` for an existing port. See [worker adapters](https://github.com/ayecue/typeport/blob/main/libs/duplex/rs/duplex-transport-worker/README.md) for mixed roles and worker startup.
