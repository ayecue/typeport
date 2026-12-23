---
rs/duplex-core: patch
rs/duplex-driver-stream: patch
rs/duplex-driver-websocket: patch
ts/@typeport/duplex-core: patch
ts/@typeport/duplex-driver-stream: patch
ts/@typeport/duplex-driver-websocket: patch
ts/@typeport/duplex-driver-http: patch
---

The 16 MiB limit on bytes awaiting transmission now counts the batches a driver has queued but not yet written, through the new `Driver::queued_bytes` (Rust) and `Driver.getQueuedBytes` (TypeScript), which default to 0. The stream drivers report their unwritten bytes, so new writes over a stream whose peer stopped reading fail as `Overload` instead of queueing without limit. A stream driver whose write fails drops its queue and reports no queued bytes.

WebSocket drivers count outstanding bytes through flush in Rust and while connecting or buffered by the browser in TypeScript. The TypeScript HTTP driver counts queued and in-flight POST bodies, splits requests between complete batches at `maxPostBytes` (16 MiB by default), and creates a queue on reconnect. A single framed batch larger than the configured maximum disconnects the transport.

When only one channel is sending, both transports can send keyed bundles in order without grouping channels by bundle.
