# Typeport.Duplex.Metrics.Channel

Track [sessions, requests and overloads](https://github.com/ayecue/typeport/blob/main/docs/monitoring.md#metrics) per channel.

```csharp
using Typeport.Duplex;
using Typeport.Duplex.Diagnostics.Channel;

var options = new ChannelOptions { Observer = ChannelMetricsCollector.Instance };
var channel = new CalculatorChannel(transport, router, options);
if (channel.TryGetMetrics(out var reader))
{
    ChannelMetrics sample = reader.Read();
}
```

Read on the hub owner thread until close, then on any thread. `Read()` takes constant time. `ReadDetailed()` scans active requests to count streams waiting for credit.

`netstandard2.1` · [Typeport.Duplex.Metrics.Channel.Sources](https://github.com/ayecue/typeport/blob/main/docs/releasing.md#source-packages)
