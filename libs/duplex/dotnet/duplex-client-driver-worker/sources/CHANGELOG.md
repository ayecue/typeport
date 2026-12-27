# Typeport.Duplex.Client.Driver.Worker.Sources

## 1.0.0 · 2026-12-25

### Minor changes

- `ClientWorkerDriver.PrepareHost` creates a port pair and returns the peer port for the provider hub. Use `Prepare` for an existing port or `PrepareProcess` to launch a .NET 10 child.
