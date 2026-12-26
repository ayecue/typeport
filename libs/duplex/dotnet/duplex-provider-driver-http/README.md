# Typeport.Duplex.Provider.Driver.Http

`HttpProvider` handles one configured base path and mode. It allocates a provider-only transport
on a valid initial POST, configures it on the hub, then starts input. Reverse requests share that
transport. The driver is persistent, supports read suspension and uses untracked writes with a
16,384-item default stream window.

## ASP.NET Core (.NET 10)

```csharp
using Typeport.Duplex;
using Typeport.Duplex.Provider.Driver.Http;
using Typeport.Duplex.IO.Http;

var hub = new Hub();
hub.Start();
try
{
    using var provider = new HttpProvider(
        hub,
        new HttpOptions(HttpMode.Events, maxTransports: 256, maxRequests: 768),
        transport => new CalculatorChannel(transport, new CalculatorRouter()));
    app.Map("/duplex/{**rest}", provider.HandleAsync);
    app.Lifetime.ApplicationStopping.Register(provider.Dispose);
    await app.RunAsync();
}
finally
{
    await hub.StopAsync(() => { });
}
```

The catch-all route matches the base path and its streaming endpoints. If you use a middleware branch
such as `app.Map("/duplex", branch => branch.Run(provider.HandleAsync))`, include the branch prefix in
the configured provider path. The adapter matches `PathBase` plus `Path`. POST uses `/duplex` by default.
GET uses that same path for `LongPoll`, `/duplex/events` for `Events` and `/duplex/stream` for `Stream`.
Dispose the provider when the host begins stopping so open streams can finish before the host waits
for requests to complete.

Set `allowOrigin` explicitly for browser CORS. Keep proxy buffering
and response transformations disabled for streams. Configure authentication, TLS, request timeouts
and host limits in the host. A session ID grants access to the connection; protect it in transit.

## Portable host (.NET Standard 2.1)

Implement `HttpExchange` for the host, including case-insensitive header lookup, a request path
without query, a cancellation-aware input stream and an output stream that flushes immediately.
Await `provider.HandleAsync(exchange, requestAborted)` before completing the response. The host
retains ownership of both streams. Continue pumping a manual hub while requests are pending.

`maxTransports` bounds sessions. `maxRequests` counts concurrent GETs and POSTs, including long-lived
streams; reserve room for POSTs alongside them. The 16 MiB defaults for `maxBodyBytes` and
`maxBacklogBytes` include framing. Local handoff reduces `QueuedBytes`; only a peer cursor frees
replay capacity. Oversized submissions fail terminally with `Overload`. Polls time out after 25 s,
stream heartbeats use 15 s, and idle sessions expire after 60 s without active requests. Shutdown
stops admission, cancels requests and posts disconnects to the hub.

`Typeport.Duplex.Provider.Driver.Http.Sources` contains the same library as C# sources, for projects that
compile it into their own assembly, such as Unity plugins.
