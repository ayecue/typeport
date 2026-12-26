---
ts/@typeport/duplex-core: none
ts/@typeport/duplex-transport: none
ts/@typeport/duplex-security: none
---

Extract Noise transport encryption, Ed25519 identities, and signed batches from `@typeport/duplex-core` into `@typeport/duplex-security` (`Security`, `SecurityRole`, `SecurityOptions`, and `EntropyUnavailable`). Plain `@typeport/duplex-core` builds no longer depend on `@noble/*` packages.

`@typeport/duplex-transport` owns the record-security contract (`RecordSecurity`, `SecurityFactory`, `ReceiveOutcome`, and `ReceiveOutcomeKind`). Duplex checks the required security level and batch signing before activating a channel. Plain transports can omit `@typeport/duplex-security`.
