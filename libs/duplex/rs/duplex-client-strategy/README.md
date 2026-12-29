# duplex-client-strategy

After `Ack`, `ClientChannel::sender()` captures the session and retains the channel. Use a `BinaryWriter` codec. Import `Sender` and `Delivery` for [custom strategies](https://github.com/ayecue/typeport/blob/main/libs/duplex/README.md#custom-delivery-strategies).

Register each strategy once per transport. On each connection, call `bind_delivery` for the outgoing snapshot before `submit` or `invalidate`.
