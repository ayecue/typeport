---
rs/duplex-core: minor
rs/duplex-rs: minor
rs/duplex-test-support: none
rs/duplex-driver-process: none
rs/typecast-binary: patch
rs/typecast-binary-layout-rs: minor
rs/typecast-stream: patch
---

Rust Duplex channels can borrow incoming request data with `handle_ref`. Register it before other handlers for that request and call `into_owned()` to retain or forward the request. Bindings with borrowed requests require the 0.6 Duplex runtime contract. Existing bindings and owned handlers continue to work. Binary readers use SIMD UTF-8 validation on supported targets, and fragmented records reserve space for the tail once at least half the record has arrived.
