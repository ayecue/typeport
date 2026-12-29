# Typeport.Duplex.Client.Driver.Stream.Sources

## 1.0.0 · 2026-12-29

### Minor changes

- Connect over TCP with `ClientStreamDriver.ConnectAsync`. To use TLS, authenticate the stream first and pass it to `CreateFromStream`. Prepare the driver and attach channels on the hub thread.
