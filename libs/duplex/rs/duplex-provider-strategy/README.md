# duplex-provider-strategy

Register a [custom strategy](https://github.com/ayecue/typeport/blob/main/docs/duplex-flow-control.md#strategy-contract) once per transport. For each active client, obtain a fresh `ProviderChannel::sender()` and bind outgoing snapshots with `Sender::bind_delivery`. The sender retains the channel and requires `BinaryWriter`.

`Delivery::submit` and `Delivery::invalidate` apply only to that session, even if the listener accepts another client.
