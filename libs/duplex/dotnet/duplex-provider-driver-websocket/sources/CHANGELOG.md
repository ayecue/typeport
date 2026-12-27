# Typeport.Duplex.Provider.Driver.WebSocket.Sources

## 1.0.0 · 2026-12-25

### Minor changes

- Use `WebSocketListener` for ASP.NET Core upgrades on .NET 10. Other hosts can validate the path and origin with `UpgradePolicy`, then use `WebSocketProvider.Prepare` with an accepted connection.
