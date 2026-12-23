---
rs/duplex-core: minor
ts/@typeport/duplex-core: patch
---

Secure transports encrypt with native code: Node uses `node:crypto` for ciphers, keys and signatures, and Rust uses `ring` for ChaCha20-Poly1305. Browsers and WebAssembly keep the previous implementations. The encrypted format is unchanged, so old and new peers connect. Building the Rust `security` feature now needs a C compiler, except for WebAssembly.
