# Typeport.Duplex.Client.Driver.Worker

Prepare a persistent, tracked client on a managed port. The client can run at either end of the pair.

```csharp
using Typeport.Duplex;
using Typeport.Duplex.Client.Driver.Worker;

var hub = new Hub();
using var owner = ClientWorkerDriver.PrepareHost(hub, out var peer);
// Register client channels on owner.Transport, then transfer peer to another hub.
owner.Start();
// Pump hub.RunReadyWork() in the host loop.
```

For an existing port call `ClientWorkerDriver.Prepare(hub, port)`. Dispose an unused peer if
transfer fails. After transfer each hub owns its prepared transport. Stopping either hub or
disposing either owner aborts outstanding writes and disconnects the other end. Use
`ClientWorkerDriver.Attachment` with `WorkerPort.Prepare` for a mixed connection.

Managed ports target .NET Standard 2.1 and .NET 10. Only the desktop target supports child
processes. Threaded workers and child processes are unsupported in WebGL.

## Desktop process pipes

```csharp
var start = new System.Diagnostics.ProcessStartInfo("calculator-worker")
{
    UseShellExecute = false,
    RedirectStandardInput = true,
    RedirectStandardOutput = true,
};
using var process = ClientWorkerDriver.PrepareProcess(hub, start);
// Register client channels on process.Transport.
process.Start();
```

The child provider calls `ProviderWorkerDriver.PrepareStandardIO(hub)` and starts after
registering its channels. To run the client in the child, call `ClientWorkerDriver.PrepareStandardIO`
there instead. Reserve stdout for length-delimited `stdio` traffic and leave stderr inherited for
diagnostics. Local completion follows a successful flush. Disposing the parent owner terminates
the launched child, including during setup.

`Typeport.Duplex.Client.Driver.Worker.Sources` contains the same library as C# sources, for projects that
compile it into their own assembly, such as Unity plugins.
