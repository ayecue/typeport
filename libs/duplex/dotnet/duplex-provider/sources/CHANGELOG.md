# Typeport.Duplex.Provider.Sources

## 1.0.0 · 2026-12-29

### Minor changes

- Attach the generated `ProviderChannel` to a provider transport. Override `HandleHandshake` to accept or deny a declared handshake asynchronously.

- Providers activate a session when its acknowledgment commits. Repeated opens cannot replace a pending acceptance, and queued messages cannot cross into a replacement session.

- Use the same version and package variant throughout. MSBuild reports `TPD001` for a version mismatch and `TPD002` for mixing source and assembly variants of the same library.
