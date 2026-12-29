# Typeport.Duplex.Transport.Worker

`Typeport.Duplex.IO.Worker.WorkerPort.CreatePair()` returns two ports and starts no threads. Transfer each port once. Run or pump both hubs.

```csharp
var owner = port.Prepare(hub, ClientWorkerDriver.Attachment, ProviderWorkerDriver.Attachment);
// Attach both roles on this hub's thread.
owner.Transport.OnShutdown += owner.Dispose;
owner.Start();
```

Dispose an unused port directly or a prepared owner on its hub. Closing either end disconnects the pair and aborts pending writes.

Each direction accepts one outstanding record, including protection bytes (`maxRecordBytes` defaults to 16 MiB). Paused reads delay receipts. A receipt confirms delivery to the peer hub. Asynchronous handlers may still be running.

The .NET 10 process adapter uses binary stdin and stdout. Writes complete after flushing. Closing the parent's pipes terminates the child.
