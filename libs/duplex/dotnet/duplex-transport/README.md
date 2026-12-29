# Typeport.Duplex.Transport

`Transport` routes a connection's records between an `IDriver` and its channels. `Prepare` takes ownership of the driver. `Start()` can deliver records or disconnect immediately.

```csharp
using var owner = Transport.Prepare(hub, driver);
// Attach channels to owner.Transport before starting.
owner.Start();
// Keep owner alive for the connection's lifetime.
```

Prepare, start and dispose on the hub's owner thread. Disposal also cleans up failed setup. See [custom drivers](https://github.com/ayecue/typeport/blob/main/libs/duplex/dotnet/README.md#custom-drivers) for submission and capacity rules.

`netstandard2.1` · [Typeport.Duplex.Transport.Sources](https://github.com/ayecue/typeport/blob/main/docs/releasing.md#source-packages)
