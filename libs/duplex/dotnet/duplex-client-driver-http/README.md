# Typeport.Duplex.Client.Driver.Http

Use the provider's base URL and [HTTP mode](https://www.nuget.org/packages/Typeport.Duplex.Transport.Http). `HttpDriver` adds the GET suffix for `Events` or `Stream`.

```csharp
using Typeport.Duplex;
using Typeport.Duplex.Client.Driver.Http;
using Typeport.Duplex.IO.Http;

var hub = new Hub();
var options = new ClientHttpOptions(new Uri("https://example.org/duplex"), HttpMode.Events);
using var owner = Transport.Prepare(hub, new HttpDriver(options));
var user = new UserChannel(owner.Transport, new UserRouter());
owner.Start();
// Call hub.RunReadyWork() each turn of the host loop within this scope.
```

Dispose `owner` on the hub thread after the last exchange. Disposal cancels requests and drops queued output. Writes are untracked. POSTs run serially without retries. POST, record and queue limits default to 16 MiB each. The queue includes the active POST.

If you supply `HttpClient`, you own it. Disable redirects, retries and default Duplex headers. Allow concurrent GET and POST, cancellation and streamed responses. WebGL requires a separate HTTP bridge.

After clean EOF, a streaming GET reopens only if the [receive cursor](https://github.com/ayecue/typeport/blob/main/docs/duplex-flow-control.md#http-receive-cursor) advanced. Empty long polls always repeat.
