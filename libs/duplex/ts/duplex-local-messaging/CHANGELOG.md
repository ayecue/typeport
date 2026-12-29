# duplex-local-messaging

## 1.0.0 · 2026-12-29

### Minor changes

- Exchange binary batches, acknowledgments and disconnect messages over local ports. Worker connections and relays use the same port protocol.

- Use `PortRecordCodec.decodeBatch` and `PortRecordCodec.decodeDisconnect` to distinguish data from port controls. The control tags are `BATCH_RECEIVE_TAG` and `PORT_DISCONNECT_TAG`.
