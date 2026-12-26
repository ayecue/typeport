# duplex-metrics-channel

## 1.0.0 · 2026-12-25

### Minor changes

- Read session, exchange and overload metrics of a channel. Enable them with `ChannelOptions::with_metrics` from `ChannelMetricsOptions`, then call `channel.metrics()` from `ChannelMetricsExt`. `ChannelMetricsReader::read_detailed` also counts the writers that wait for credit.
