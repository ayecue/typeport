# Typeport.Duplex.Provider.Driver.Stream

Byte streams for the provider channels of [typeport](https://github.com/ayecue/typeport) in C#. `TcpServer` accepts TCP
connections. `ProviderStreamDriver` adopts a `TcpClient`, a `System.IO.Stream` such as an authenticated `SslStream`, or
the separate streams of standard I/O.

```csharp
using var server = new TcpServer(
    hub,
    new IPEndPoint(IPAddress.Loopback, 4000),
    (transport, driver) =>
    {
        transport.OnShutdown += driver.Dispose;
        new CalculatorChannel(transport, new Calculator());
    }
);
server.Start();
```

The callback runs on the hub and attaches the channels before the first read. The application owns each accepted
connection. Dispose the driver on `OnShutdown` to finish queued output, or call `driver.Abort()` to close immediately.
The callback can take just `transport` if it needs no driver access. Disposing the server only stops further accepts.
At most 16 accepted clients wait for the hub.

For TLS over TCP, authenticate the `SslStream` in the host, then use
`ProviderStreamDriver.CreateFromStream(sslStream, "tcp")` to retain the protocol's TCP flavour.

[Typeport.Duplex.Transport.Stream](https://www.nuget.org/packages/Typeport.Duplex.Transport.Stream) describes write
completion, limits and shutdown.

It targets `netstandard2.1`.
[libs/duplex/dotnet/README.md](https://github.com/ayecue/typeport/blob/main/libs/duplex/dotnet/README.md) describes the
C# libraries. `Typeport.Duplex.Provider.Driver.Stream.Sources` carries the same library as C# sources, for projects that
compile it into their own assembly, such as Unity plugins.
