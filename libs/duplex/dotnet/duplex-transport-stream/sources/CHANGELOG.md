# Typeport.Duplex.Transport.Stream.Sources

## 1.0.0 · 2026-12-25

### Minor changes

- `StreamDriver` owns connected streams and writes length-prefixed records. `CreateFromTcpClient` accepts a connected socket and a role selection. Reads pause when pending records or bytes reach the hub limits.

- `Dispose()` lets an accepted record finish even when reads are paused. `Abort()` and the five-second close timeout interrupt a blocked write.
