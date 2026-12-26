# Typeport.Duplex.Metrics.Transport

Optional metrics of a Typeport Duplex transport: records, bytes, occupancy, and read pressure.

```csharp
using Typeport.Duplex;
using Typeport.Duplex.Diagnostics.Network;

var options = new TransportOptions(TransportMetricsCollector.Instance);
var owner = Transport.Prepare(hub, driver, options);
if (owner.Transport.TryGetMetrics(out var reader))
{
    TransportMetrics sample = reader.Read();
}
```

Transports can share the options; each records separately. Read on the hub's owner until the transport has ended, then
on any thread. A reader doesn't retain its transport.

`RecordsSubmitted` counts records passed to the driver. `RecordsCompleted` counts those it has finished writing, and is
null for a driver that doesn't track completion. `SubmissionFailures` is null for a driver without `IFailureReports`.

It targets `netstandard2.1` and references only `Typeport.Duplex.Transport`. Without it, the runtime records nothing. It
works with or without the other collectors: `Typeport.Duplex.Metrics.Channel` and `Typeport.Duplex.EventLog`.

`Typeport.Duplex.Metrics.Transport.Sources` contains the same library as C# sources, for projects that
compile it into their own assembly, such as Unity plugins.
