# Typeport.Duplex.Client.Driver.Http

Portable `HttpClient` driver (`netstandard2.1`) for client channels, including reverse requests.
Choose the same `HttpMode.LongPoll`, `HttpMode.Events` or `HttpMode.Stream` as the provider.

```csharp
using Typeport.Duplex;
using Typeport.Duplex.Client.Driver.Http;
using Typeport.Duplex.IO.Http;

// Run on the hub owner. Keep the owner alive through the application's last exchange.
var driver = new HttpDriver(new HttpOptions(new Uri("https://example.org/duplex"), HttpMode.Events));
var owner = Transport.Prepare(hub, driver);
try
{
    var user = new UserChannel(owner.Transport, new UserRouter());
    owner.Start();
}
catch
{
    owner.Dispose();
    throw;
}
```

Dispose `owner` on the hub when finished. Disposal aborts active requests and discards queued output.
Disposing a started driver directly posts `ConnectionLoss` to the hub.
The default driver owns its HTTP client and disables redirects. A supplied `HttpClient` remains
caller-owned: disable automatic redirects, retries and default Duplex headers. Allow concurrent
GET and POST requests and use a handler that streams response bodies and supports cancellation.
The driver requires a native HTTP implementation; browser WebGL needs a separate bridge.

Each of `maxPostBytes`, `maxQueuedBytes` and `maxRecordBytes` defaults to 16 MiB. The first two
include length headers, including the active POST. The last bounds the binary record including
its sequence or the decoded event batch. A refused submission ends the connection with `Overload`.
POSTs are serialized and never retried. A streaming client can send an empty POST to acknowledge
received records. When an event or binary stream ends cleanly, the client opens another GET with
the same transport ID only if the receive cursor advanced during that GET. Heartbeats or duplicates
alone end the transport at EOF. Long polling continues even after an empty response.

The driver is persistent, uses a default 16,384-item stream window and reports untracked submissions.
An empty queue gives no guarantee of remote processing.

`Typeport.Duplex.Client.Driver.Http.Sources` contains the same library as C# sources, for projects that
compile it into their own assembly, such as Unity plugins.
