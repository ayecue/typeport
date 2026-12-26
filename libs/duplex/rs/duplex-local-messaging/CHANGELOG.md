# duplex-local-messaging

## 1.0.0 · 2026-12-25

### Minor changes

- `Port::create_pair` connects two local tasks that exchange Duplex batches. `PortSender::send` waits until the receiver has acknowledged the previous batch, so at most one batch is outstanding in each direction.

  `PortReceiver::receive` acknowledges immediately. To forward a batch, use `receive_pending` and call `acknowledge` after the destination has flushed. Dropping the batch without acknowledging it closes that direction.
