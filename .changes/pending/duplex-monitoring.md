---
rs/duplex-core: none
rs/duplex-transport: none
rs/duplex-channel: none
rs/duplex-metrics-transport: none
rs/duplex-metrics-channel: none
rs/duplex-event-log: none
ts/@typeport/duplex-core: none
ts/@typeport/duplex-transport: none
ts/@typeport/duplex-channel: none
ts/@typeport/duplex-metrics-transport: none
ts/@typeport/duplex-metrics-channel: none
ts/@typeport/duplex-event-log: none
dotnet/Typeport.Duplex.Core: none
dotnet/Typeport.Duplex.Core.Sources: none
dotnet/Typeport.Duplex.Transport: none
dotnet/Typeport.Duplex.Transport.Sources: none
dotnet/Typeport.Duplex.Channel: none
dotnet/Typeport.Duplex.Channel.Sources: none
dotnet/Typeport.Duplex.Metrics.Transport: none
dotnet/Typeport.Duplex.Metrics.Transport.Sources: none
dotnet/Typeport.Duplex.Metrics.Channel: none
dotnet/Typeport.Duplex.Metrics.Channel.Sources: none
dotnet/Typeport.Duplex.EventLog: none
dotnet/Typeport.Duplex.EventLog.Sources: none
---

Add independent opt-in metrics and bounded event logging for transports and channels across Rust, TypeScript, and .NET, both disabled by default.

Rust applications can select `duplex-metrics-transport`, `duplex-metrics-channel`, and `duplex-event-log` independently. TypeScript applications can install `@typeport/duplex-metrics-transport` for `MetricsReader`, `@typeport/duplex-metrics-channel` for `ChannelMetricsReader`, and `@typeport/duplex-event-log` for `LogReader` in any combination. .NET applications can reference `Typeport.Duplex.Metrics.Transport`, `Typeport.Duplex.Metrics.Channel`, and `Typeport.Duplex.EventLog` independently. Pass `TransportMetricsCollector.Instance`, an `EventLogCollector` or both to `TransportOptions`, and set `ChannelOptions.Observer` to `ChannelMetricsCollector.Instance`. Call `TryGetMetrics` on the transport or channel for its metrics reader, and `TryTakeLogReader` on the transport for its only log reader. The transport owner records the final counts and events at shutdown. Exporters can read them without delaying protocol traffic.
