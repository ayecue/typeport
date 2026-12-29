# duplex-opentelemetry

Use your application's OpenTelemetry 0.33 providers, exporters and shutdown policy. Enable collectors before creating the transport and channel:

```rust
use duplex_channel::ChannelOptions;
use duplex_event_log::{EventLogOptions, LogLevel};
use duplex_metrics_channel::ChannelMetricsOptions;
use duplex_metrics_transport::TransportMetricsOptions;
use duplex_transport::TransportOptions;

let transport_options = TransportOptions::new()
    .with_metrics()
    .with_logger(LogLevel::Information, 64).unwrap();
let channel_options = ChannelOptions::default().with_metrics();
```

Register each source once with one long-lived sampler per meter. Call `record` on the Duplex owner thread at your sampling interval and after closing. The first sample counts all activity so far. Later samples add each reader's deltas. Gauges sum available readings from live sources, grouped by role for channels. Transport flags count how many transports report each condition. The SDK reads copied totals; retain the sampler through the final collection.

```rust
use duplex_event_log::EventLogExt;
use duplex_metrics_channel::ChannelMetricsExt;
use duplex_metrics_transport::TransportMetricsExt;
use duplex_opentelemetry::{Metrics, SCOPE};
use opentelemetry::metrics::MeterProvider;

let mut metrics = Metrics::new(&meters.meter(SCOPE));
metrics.add_transport(transport.metrics().unwrap());
metrics.add_channel(channel.metrics().unwrap());
let mut log = transport.take_log_reader().unwrap();
metrics.record();
```

Set `rpc.method` to the protocol message name. Either channel role can send (`Outgoing`, client span) or handle (`Incoming`, server span) a request. Pass an application parent as below, `None` to inherit the current context, or `Some(&Context::new())` for a root. Duplex sends no trace context on the wire.

```rust
use duplex_opentelemetry::{RequestDirection, RequestSpan};
use opentelemetry::trace::TracerProvider;

let tracer = traces.tracer(SCOPE);
let span = RequestSpan::start(&tracer, RequestDirection::Outgoing, "Add", Some(&parent));
let result = call().await;
for event in log.read(8) {
    span.record_event(event);
}
span.finish(&result);
```

Select relevant events if a transport serves multiple calls. `finish` reports failures as `_OTHER` without formatting the error. Use `span.fail(code)` for a known Duplex `ErrorCode`. Dropping the guard ends the span.
