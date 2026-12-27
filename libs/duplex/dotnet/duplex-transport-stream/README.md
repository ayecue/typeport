# Typeport.Duplex.Transport.Stream

`Typeport.Duplex.IO.Stream.StreamDriver` owns its streams and frames each batch with a length prefix. For both roles on an authenticated TCP stream:

```csharp
var roles = DriverRoles.Client | DriverRoles.Provider;
var driver = StreamDriver.CreateFromStream(sslStream, roles, "tcp");
var owner = driver.Prepare(hub);
// Attach channels to owner.Transport on the hub thread.
owner.Transport.OnShutdown += owner.Dispose;
owner.Start();
```

`"tcp"` selects protocol settings. TLS alone cannot satisfy a protocol's Duplex security requirement. Use `CreateFromStdio` for separate streams and reserve stdout for records.

Reads pause at 8 records or 256 KiB pending, allowing one larger record alone. A truncated record ends the connection with `FailureCategory.Framing`. Writes complete individually after flushing. Early disposal drops queued output and allows the active write five seconds to finish. `driver.Abort()` closes immediately.
