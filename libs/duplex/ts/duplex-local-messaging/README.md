# @typeport/duplex-local-messaging

Worker drivers and relays exchange these records with each other and the Rust WebAssembly driver.
Applications use a worker driver or `@typeport/duplex-relay`. Custom port drivers import `BATCH_RECEIVED`,
`PORT_DISCONNECTED` and `PortRecordCodec` from `@typeport/duplex-local-messaging`.

| Former `@typeport/duplex-core/port` function | Method                             |
| -------------------------------------------- | ---------------------------------- |
| `parseDisconnectReason`                      | `PortRecordCodec.decodeDisconnect` |
| `readPortBytes`                              | `PortRecordCodec.decodeBatch`      |

`decodeBatch` accepts a `Uint8Array` view or an `ArrayBuffer` without copying. `decodeDisconnect` returns
`undefined` for unrelated messages and `ErrorCode.ConnectionLoss` for a disconnect with an invalid reason.
`encodeDisconnect` creates the message that it reads. The port controls stay local to the port.
