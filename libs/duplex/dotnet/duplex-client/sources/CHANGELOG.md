# Typeport.Duplex.Client.Sources

## 1.0.0 · 2026-12-25

### Minor changes

- Use the generated `ClientChannel` with a client driver. Register channels before starting the transport. `OnAck` signals an active connection. The client can initiate calls and handle reverse requests.

- Use the same version and package variant throughout. MSBuild reports `TPD001` for a version mismatch and `TPD002` for mixing source and assembly variants of the same library.
