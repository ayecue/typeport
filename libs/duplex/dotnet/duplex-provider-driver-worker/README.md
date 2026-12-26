# Typeport.Duplex.Provider.Driver.Worker

Attach a provider to a managed port received from another hub. Register the provider channels
on the local hub before starting the reader.

```csharp
using Typeport.Duplex;
using Typeport.Duplex.IO.Worker;
using Typeport.Duplex.Provider.Driver.Worker;

PreparedTransport Attach(Hub hub, WorkerPort port, Action<Transport> configure)
{
    var owner = ProviderWorkerDriver.Prepare(hub, port);
    try
    {
        configure(owner.Transport);
        owner.Start();
        return owner;
    }
    catch
    {
        owner.Dispose();
        throw;
    }
}
```

To host the pair locally call `ProviderWorkerDriver.PrepareHost(hub, out var peer)` and pass the
peer to another hub. Dispose the peer if transfer fails. Use `ProviderWorkerDriver.Attachment`
with `WorkerPort.Prepare` for a mixed connection. A port accepts one outstanding record per
direction. Pausing reads delays the corresponding receipt. Stopping either hub or disposing
either prepared owner disconnects both ends.

Managed ports target .NET Standard 2.1 and .NET 10. Only the desktop target supports child
processes. Threaded workers and child processes are unsupported in WebGL.

## Desktop process pipes

In the child, call `ProviderWorkerDriver.PrepareStandardIO(hub)`, attach channels to the
returned owner's `Transport`, then call `Start()`. Keep stdout exclusively for binary protocol
records and send diagnostics to stderr.

To host a child client, use `ProviderWorkerDriver.PrepareProcess(hub, startInfo)`. Set
`UseShellExecute = false`, redirect standard input and output and leave standard error inherited.
The child calls `ClientWorkerDriver.PrepareStandardIO` on its hub. The stream adapter frames each
`stdio` record and confirms a local write after flushing. Disposing the parent owner terminates
the launched child, including during setup.

`Typeport.Duplex.Provider.Driver.Worker.Sources` contains the same library as C# sources, for projects that
compile it into their own assembly, such as Unity plugins.
