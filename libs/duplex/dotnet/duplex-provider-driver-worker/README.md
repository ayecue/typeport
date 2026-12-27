# Typeport.Duplex.Provider.Driver.Worker

Run `Attach` on the provider hub's thread with the port from [`ClientWorkerDriver.PrepareHost`](https://www.nuget.org/packages/Typeport.Duplex.Client.Driver.Worker).

```csharp
using Typeport.Duplex;
using Typeport.Duplex.IO.Worker;
using Typeport.Duplex.Provider.Driver.Worker;

void Attach(Hub hub, WorkerPort port)
{
    var owner = ProviderWorkerDriver.Prepare(hub, port);
    try
    {
        new CalculatorChannel(owner.Transport, calculatorRouter);
        owner.Transport.OnShutdown += owner.Dispose;
        owner.Start();
    }
    catch { owner.Dispose(); throw; }
}
```

Transfer each port once. Dispose an unused port if transfer fails. Stopping either hub or disposing either owner disconnects the pair.

In a .NET 10 child process, replace `Prepare(hub, port)` with `PrepareStdio(hub)`. Reserve stdout for binary records and send diagnostics to stderr.
