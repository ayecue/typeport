# Typeport.Duplex.Provider.Driver.Http

In ASP.NET Core (.NET 10), map both the POST path and the [mode's GET route](https://www.nuget.org/packages/Typeport.Duplex.Transport.Http). The first valid POST creates a session and runs the channel callback on the hub.

```csharp
using Typeport.Duplex.IO.Http;
using Typeport.Duplex.Provider.Driver.Http;

var options = new ProviderHttpOptions(HttpMode.Events, maxTransports: 256, maxRequests: 768);
using var provider = new HttpProvider(hub, options,
    transport => new CalculatorChannel(transport, calculatorRouter));
app.Map("/duplex/{**rest}", provider.HandleAsync);
app.Lifetime.ApplicationStopping.Register(provider.Dispose);
await app.RunAsync();
```

Keep the hub running until the host stops. Dispose the provider as shutdown begins so open requests can finish. Size `maxRequests` for concurrent POSTs and long-lived GETs. Set `allowOrigin` explicitly for CORS. Include `PathBase` in the configured path. Use TLS and authentication to protect session IDs. Disable proxy buffering for streams.

On .NET Standard 2.1, implement `HttpExchange` with case-insensitive headers, a path without query, cancellable input and immediate flushing. The host owns both streams and must await `provider.HandleAsync(exchange, requestAborted)` before ending the response.
