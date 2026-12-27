# Typeport.Duplex.Provider.Driver.Stream.Sources

## 1.0.0 · 2026-12-25

### Minor changes

- Replace `TcpProvider` with `TcpServer`. Its callback runs on the hub before the driver begins reading. Disposing the server stops accepts. The application owns the started connections.
