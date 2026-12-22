---
rs/duplex-core: patch
rs/duplex-driver-stream: patch
ts/@typeport/duplex-core: patch
ts/@typeport/duplex-driver-stream: patch
---

The 16 MiB limit on bytes awaiting transmission now counts the batches a driver has queued but not yet written, through the new `Driver::queued_bytes` (Rust) and `Driver.getQueuedBytes` (TypeScript), which default to 0. The stream drivers report their unwritten bytes, so new writes over a stream whose peer stopped reading fail as `Overload` instead of queueing without limit. A stream driver whose write fails drops its queue and reports no queued bytes.
