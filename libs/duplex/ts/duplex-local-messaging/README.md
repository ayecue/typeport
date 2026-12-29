# @typeport/duplex-local-messaging

TypeScript and Rust Wasm [workers](https://github.com/ayecue/typeport/blob/main/libs/duplex/ts/README.md#workers) share these port controls. Keep `BATCH_RECEIVE_TAG` and `PORT_DISCONNECT_TAG` local to the port.

`PortRecordCodec` replaces two helpers from `@typeport/duplex-core/port`:

- `decodeBatch` (formerly `readPortBytes`) returns a zero-copy view of a `Uint8Array` or `ArrayBuffer`.
- `decodeDisconnect` (formerly `parseDisconnectReason`) reads `encodeDisconnect(reason)` and maps invalid reasons to `ErrorCode.ConnectionLoss`.

Both decoders return `undefined` for unrelated messages.
