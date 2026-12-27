# duplex-metrics-transport

## 1.0.0 · 2026-12-25

### Minor changes

- Enable `collectTransportMetrics` to measure traffic, queue occupancy and writes on one transport. `getTransportMetrics` returns its reader independently of channel metrics and logging.

- Compare metric sample states using the numeric `SampleState` enum.
