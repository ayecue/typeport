# duplex-metrics-transport

## 1.0.0 · 2026-12-25

### Minor changes

- Read traffic, completion and pressure metrics of a transport. Enable them with `TransportOptions::with_metrics` from `TransportMetricsOptions`, then call `transport.metrics()` from `TransportMetricsExt`. The `MetricsReader` remains readable after the transport ends.
