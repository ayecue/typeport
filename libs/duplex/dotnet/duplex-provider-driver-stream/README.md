# Typeport.Duplex.Provider.Driver.Stream

`TcpServer` calls your handler on the hub thread before reading from each socket.

```csharp
using System.Net;
using Typeport.Duplex.Provider.Driver.Stream;

var endpoint = new IPEndPoint(IPAddress.Loopback, 4000);
using var server = new TcpServer(hub, endpoint, (transport, driver) =>
{
    transport.OnShutdown += driver.Dispose;
    new CalculatorChannel(transport, calculatorRouter);
});
server.Start();
// Keep the server in scope while accepting connections.
```

Disposing `server` stops accepts. Your application owns each started connection. Close its channels and let `OnShutdown` release the driver after writes finish. Use `driver.Abort()` for immediate closure.

For TLS, accept and authenticate the socket yourself. Call `ProviderStreamDriver.CreateFromStream(sslStream, "tcp")`, then [prepare and start the driver](https://www.nuget.org/packages/Typeport.Duplex.Transport.Stream) on the hub.
