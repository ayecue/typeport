# Typeport.Duplex.Transport.Worker.Sources

## 1.0.0 · 2026-12-29

### Minor changes

- Use `WorkerPort.CreatePair()` to connect two hubs. Each direction accepts one outstanding record. A receipt confirms delivery to the peer hub. The .NET 10 process adapter uses binary standard input and output.
