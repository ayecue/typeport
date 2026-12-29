# Typeport.Duplex.Client.Driver.Worker

Create a managed port pair on the client hub's thread. Pass `peer` to [`Attach`](https://www.nuget.org/packages/Typeport.Duplex.Provider.Driver.Worker) on the running provider hub.

```csharp
using Typeport.Duplex.Client.Driver.Worker;

using var owner = ClientWorkerDriver.PrepareHost(hub, out var peer);
var user = new UserChannel(owner.Transport, new UserRouter());
if (!workerHub.Post(() => Attach(workerHub, peer)))
{
    peer.Dispose();
    throw new InvalidOperationException("Worker hub stopped");
}
owner.Start();
// Keep this scope open while pumping hub.RunReadyWork().
```

For a port supplied by the worker, use `ClientWorkerDriver.Prepare(hub, port)`. Dispose the owner on its hub thread to disconnect both ends.

On .NET 10, `PrepareProcess(hub, startInfo)` launches a child. Disable shell execution, redirect only binary stdin and stdout, and leave stderr for logs. The child calls `ProviderWorkerDriver.PrepareStdio(hub)`. Disposing the parent owner ends the child.
