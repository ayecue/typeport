# Typeport.Duplex.Transport.Stream

Length-delimited [typeport](https://github.com/ayecue/typeport) records over byte streams in C#, shared by
`Typeport.Duplex.Client.Driver.Stream` and `Typeport.Duplex.Provider.Driver.Stream`. Most applications reference one of
those. The public namespace is `Typeport.Duplex.IO.Stream`, because `Typeport.Duplex.Transport` is a class.

`StreamDriver` adopts a `TcpClient`, a `System.IO.Stream` or a separate input and output for standard I/O. Pass
`DriverRoles.Client | DriverRoles.Provider` to run both roles on one connection:

```csharp
var driver = StreamDriver.CreateFromStdio(input, output, DriverRoles.Client);
var owner = driver.Prepare(hub);
var user = new UserChannel(owner.Transport, new UserRouter());
owner.Start();
```

- **Flavour:** `CreateFromStream` defaults to `"stream"`. Pass `"tcp"` as its third argument for an authenticated
  `SslStream` over TCP. This selects protocol settings only. TLS does not satisfy a protocol's `security` requirement.
- **Writes:** the driver accepts one record at a time and reports its completion on the hub after the write and flush.
  It refuses another record until then with `Overload`; the transport keeps later output queued.
- **Reads:** at most eight records or 256 KiB wait for the hub. A single longer record can pass alone.
- **End of input:** complete records are dispatched first. A truncated record ends the transport with
  `FailureCategory.Framing`. With separate streams, the record being written is still finished.
- **Shutdown:** the driver owns its streams. `Dispose` finishes the accepted record for up to 5 seconds; output still
  queued in the transport is lost. Dispose the driver in `Transport.OnShutdown` to send it all. `Abort` closes
  immediately and interrupts socket I/O. Stopping the hub disposes the driver.
- **Standard I/O:** the driver does not start or stop processes. Keep other text out of the output stream.

It targets `netstandard2.1`.
[libs/duplex/dotnet/README.md](https://github.com/ayecue/typeport/blob/main/libs/duplex/dotnet/README.md) describes the
C# libraries. `Typeport.Duplex.Transport.Stream.Sources` carries the same library as C# sources, for projects that
compile it into their own assembly, such as Unity plugins.
