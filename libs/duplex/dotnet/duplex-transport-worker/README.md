# Typeport.Duplex.Transport.Worker

Managed worker ports for .NET Standard 2.1. Each end belongs to one `Hub`. Use two manually
pumped hubs or start dedicated hubs before attaching. A port creates no threads.

```csharp
using Typeport.Duplex;
using Typeport.Duplex.IO.Worker;
using Typeport.Duplex.Client.Driver.Worker;
using Typeport.Duplex.Provider.Driver.Worker;

var left = new Hub();
var right = new Hub();
var (first, second) = WorkerPort.CreatePair();
using var a = first.Prepare(left, ClientWorkerDriver.Attachment, ProviderWorkerDriver.Attachment);
using var b = second.Prepare(right, ProviderWorkerDriver.Attachment, ClientWorkerDriver.Attachment);
// Register channels on a.Transport and b.Transport before starting either reader.
a.Start();
b.Start();
// Call left.RunReadyWork() and right.RunReadyWork() in the host loop.
```

For one local role use that role's `Prepare` or `PrepareHost`. Transfer each port once. Dispose
an unused port to cancel transfer. After transfer, dispose the prepared owner on its hub.
Closing either end or stopping either hub disconnects the pair and aborts unfinished writes.

`port` is persistent and tracked. Each direction accepts one complete record, up to 16 MiB by
default including protection bytes. `CreatePair(maxRecordBytes)` sets the limit for both ends.
The sender retains the outstanding byte count while the reader is paused, before it starts and
until the sender hub processes the receipt. The peer acknowledges local delivery even with no
channels attached. A receipt says nothing about asynchronous handler completion. An oversized
or overlapping direct submission fails with `Overload`; the driver keeps no retry queue.

The .NET 10 target also supplies the process adapter used by both role packages. It uses
`Typeport.Duplex.Transport.Stream` to frame binary stdin and stdout. The parent owns the child:
closing the pipes terminates it, including after failed preparation or disposal before startup.
The driver closes pipes asynchronously so the hub never waits for process exit. The .NET Standard
build excludes the adapter and its stream dependency. WebGL threaded workers and child processes
are unsupported.

`Typeport.Duplex.Transport.Worker.Sources` provides the same library as C# source files for
projects that compile it into their own assembly, including Unity plugins.
