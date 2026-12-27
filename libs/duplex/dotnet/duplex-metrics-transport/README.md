# Typeport.Duplex.Metrics.Transport

Track [records, bytes and queue occupancy](https://github.com/ayecue/typeport/blob/main/docs/monitoring.md#metrics) per transport.

```csharp
using Typeport.Duplex;
using Typeport.Duplex.Diagnostics.Network;

var options = new TransportOptions(TransportMetricsCollector.Instance);
using var owner = Transport.Prepare(hub, driver, options);
if (owner.Transport.TryGetMetrics(out var reader))
{
    TransportMetrics sample = reader.Read();
}
```

Read on the hub owner thread until the transport ends, then on any thread. `RecordsCompleted` and `SubmissionFailures` are null when the driver lacks the corresponding reports.

`netstandard2.1` · [Typeport.Duplex.Metrics.Transport.Sources](https://github.com/ayecue/typeport/blob/main/docs/releasing.md#source-packages)
