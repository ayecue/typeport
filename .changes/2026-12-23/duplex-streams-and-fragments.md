---
rs/duplex-core: patch
rs/typecast-stream: patch
ts/@typeport/duplex-core: patch
---

Duplex updates adaptive stream windows only when the largest observed item grows and stops replenishing credit when draining completed responses. Rust routes reassembled requests without copying the complete frame and avoids doubling the assembly buffer for a short final chunk.

TypeScript `sendAll` finishes when the last item uses the remaining credit and excludes waits for response credit from the handler timeout. Channels sharing a batch now use integer fragment sizes in bytes even when the batch length is not evenly divisible among them.

On Node.js, Duplex uses `Buffer.concat` for large contiguous payloads in the final slice. Drivers still receive an independently transferable `Uint8Array` for each batch.
