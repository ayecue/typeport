# Typeport.Duplex.OpenTelemetry

Optional `ActivitySource` and `Meter` instrumentation for `netstandard2.1`. Install this package or `Typeport.Duplex.OpenTelemetry.Sources` to compile the code into your assembly.

## Setup

With `OpenTelemetry` and `OpenTelemetry.Exporter.OpenTelemetryProtocol` in the host, configure the providers once:

```csharp
using System.Diagnostics;
using OpenTelemetry;
using OpenTelemetry.Metrics;
using OpenTelemetry.Trace;
using Typeport.Duplex;
using Typeport.Duplex.Diagnostics.Channel;
using Typeport.Duplex.Diagnostics.Events;
using Typeport.Duplex.Diagnostics.Network;
using Typeport.Duplex.OpenTelemetry;

using var telemetry = new DuplexTelemetry();
using var metrics = Sdk.CreateMeterProviderBuilder()
    .AddMeter(DuplexTelemetry.Scope).AddOtlpExporter().Build();
using var traces = Sdk.CreateTracerProviderBuilder()
    .AddSource(DuplexTelemetry.Scope).AddOtlpExporter().Build();
```

Share one `DuplexTelemetry` across hubs. Run exporters and provider shutdown outside the hub.

## Metrics

Enable the collectors at construction, then sample periodically on the hub owner:

```csharp
var transportOptions = new TransportOptions(
    TransportMetricsCollector.Instance, new EventLogCollector(new LogOptions(LogSeverity.Information)));
var channelOptions = new ChannelOptions { Observer = ChannelMetricsCollector.Instance };

// After constructing the transport and channel with these options:
if (transport.TryGetMetrics(out var network))
    telemetry.Record(network);
if (channel.TryGetMetrics(out var calls))
    telemetry.Record(calls, Role.Client, detailed: true);
```

`TryGetMetrics` returns the same reader each time. The first sample contributes lifetime totals, then only increases. Record once after close to include final counts and remove occupancy. `detailed: true` scans active requests for the `waiting_for_credit` gauge. The SDK sums cached active gauges, omitting unavailable values. Channel metrics use the local `typeport.duplex.role` (`client` or `provider`).

## Requests and events

Set `rpc.method` to the protocol message name. Start outgoing calls on the hub owner with `ActivityKind.Client`, including reverse calls from a provider. Use `ActivityKind.Server` in the receiving handler.

```csharp
ActivityContext parent = applicationActivity.Context;
var result = await telemetry.TraceRequestAsync(
    "Divide", ActivityKind.Client, () => user.DivideAsync(new Divide(5, 0)), parent);
```

Omitting the application parent follows `Activity.Current`. Duplex sends no trace context on the wire. `typeport.duplex.request` spans report `error.type` as `failure` for declared `CallResult` failures, a channel reason such as `connection_loss`, or the exception type name. Exceptions propagate. Supply `isFailure` for custom results.

For manual spans use `using var span = telemetry.StartRequest("Divide", ActivityKind.Server, parent);` and set the status before disposal. Take the log reader once with `TryTakeLogReader` and read bounded batches on the hub owner. Attach relevant entries with `span.AddLogEvent(entry)`. Events carry only level, role, reason, failure category and handshake state when available.
