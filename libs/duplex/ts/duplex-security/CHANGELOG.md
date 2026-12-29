# duplex-security

## 1.0.0 · 2026-12-29

### Minor changes

- Import `Security`, `SecurityRole`, `SecurityOptions` and `EntropyUnavailable` from `@typeport/duplex-security`. This optional package supplies Noise encryption, Ed25519 identities and batch signing.

- Custom security implementations use `RecordSecurity`, `SecurityFactory`, `ReceiveOutcome` and `ReceiveOutcomeKind` from `@typeport/duplex-transport`. The transport checks security requirements before routing messages.
