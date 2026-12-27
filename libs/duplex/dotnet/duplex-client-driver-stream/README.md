# Typeport.Duplex.Client.Driver.Stream

`ConnectAsync` can finish on any thread. Post channel setup to the running hub.

```csharp
using Typeport.Duplex.Client.Driver.Stream;

var driver = await ClientStreamDriver.ConnectAsync("localhost", 4000, cancellation);
var posted = hub.Post(() =>
{
    var owner = driver.Prepare(hub);
    try
    {
        var user = new UserChannel(owner.Transport, new UserRouter());
        owner.Transport.OnShutdown += owner.Dispose;
        owner.Start();
    }
    catch { owner.Dispose(); throw; }
});
if (!posted) driver.Dispose();
```

For TLS, authenticate the `SslStream` first, then use `ClientStreamDriver.CreateFromStream(sslStream, "tcp")`. The [driver](https://www.nuget.org/packages/Typeport.Duplex.Transport.Stream) owns the stream. Close channels to finish writes or call `driver.Abort()` to close immediately.
