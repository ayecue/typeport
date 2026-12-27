---
rs/duplex-core: none
rs/duplex-transport: none
rs/duplex-channel: none
rs/duplex-metrics-transport: none
rs/duplex-metrics-channel: none
rs/duplex-event-log: none
rs/duplex-opentelemetry: none
ts/@typeport/duplex-core: none
ts/@typeport/duplex-transport: none
ts/@typeport/duplex-channel: none
ts/@typeport/duplex-metrics-transport: none
ts/@typeport/duplex-metrics-channel: none
ts/@typeport/duplex-event-log: none
ts/@typeport/duplex-opentelemetry: none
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
dotnet/Typeport.Duplex.OpenTelemetry: none
dotnet/Typeport.Duplex.OpenTelemetry.Sources: none
---

Enable transport metrics, channel metrics and bounded event logs independently. All three default to off.

Use `duplex-opentelemetry`, `@typeport/duplex-opentelemetry` or `Typeport.Duplex.OpenTelemetry` to export metrics and trace requests with your OpenTelemetry SDK. Applications supply parent context. The wire format is unchanged.
