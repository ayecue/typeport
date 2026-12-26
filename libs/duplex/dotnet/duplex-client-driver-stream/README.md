# Typeport.Duplex.Client.Driver.Stream

Byte streams for the client channels of [typeport](https://github.com/ayecue/typeport) in C#. `ClientStreamDriver`
connects over TCP or adopts a `TcpClient`, a `System.IO.Stream` such as an authenticated `SslStream`, or the separate
streams of standard I/O. The package contains no listener.

```csharp
var driver = await ClientStreamDriver.ConnectAsync("localhost", 4000, cancellation);
hub.Post(() =>
{
    var owner = driver.Prepare(hub);
    var user = new UserChannel(owner.Transport, new UserRouter());
    owner.Start();
});
```

`Prepare` and `Start` run on the hub's owner. Dispose the driver to close the connection.
For TLS over TCP, authenticate the `SslStream` in the host, then use
`ClientStreamDriver.CreateFromStream(sslStream, "tcp")` to retain the protocol's TCP flavour.

[Typeport.Duplex.Transport.Stream](https://www.nuget.org/packages/Typeport.Duplex.Transport.Stream) describes write
completion, limits and shutdown.

It targets `netstandard2.1`.
[libs/duplex/dotnet/README.md](https://github.com/ayecue/typeport/blob/main/libs/duplex/dotnet/README.md) describes the
C# libraries. `Typeport.Duplex.Client.Driver.Stream.Sources` carries the same library as C# sources, for projects that
compile it into their own assembly, such as Unity plugins.
