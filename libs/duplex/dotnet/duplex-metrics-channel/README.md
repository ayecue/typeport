# Typeport.Duplex.Metrics.Channel

Optional metrics of a Typeport Duplex channel: sessions, requests, health, and overload.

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

Only channels whose options contain the collector record. Read on the hub's owner until the channel has closed, then on
any thread. A reader doesn't retain its channel. `ReadDetailed` also counts the streams waiting for credit, which takes
time proportional to the active requests.

An overload counts once, on the first observed channel that it passes through.

It targets `netstandard2.1` and references only `Typeport.Duplex.Channel`. Without it, the runtime records nothing. It
works with or without the other collectors: `Typeport.Duplex.Metrics.Transport` and `Typeport.Duplex.EventLog`.

`Typeport.Duplex.Metrics.Channel.Sources` contains the same library as C# sources, for projects that
compile it into their own assembly, such as Unity plugins.
