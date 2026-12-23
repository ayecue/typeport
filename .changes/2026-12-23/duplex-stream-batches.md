---
rs/duplex-core: patch
ts/@typeport/duplex-core: patch
ts/@typeport/duplex-driver-stream: patch
ts/@typeport/typecast-core: minor
ts/@typeport/typecast-binary: minor
ts/@typeport/typecast-stream: patch
---

Small writes queued behind a large Duplex request no longer flush a fragment on every write. Rust and TypeScript preserve channel order and count all pending bytes toward the transport limit. The Node stream driver groups large socket batches with their length headers without copying the payload. TypeScript length-prefixed envelopes can expose `readRecordHeader` so the stream reader can assemble split records directly in the receiving array.
