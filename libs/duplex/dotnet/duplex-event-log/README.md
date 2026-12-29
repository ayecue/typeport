# Typeport.Duplex.EventLog

Record transport and channel events without payloads, peer text, request IDs or connection numbers.

```csharp
using Typeport.Duplex;
using Typeport.Duplex.Diagnostics.Events;
var log = new EventLogCollector(new LogOptions(LogSeverity.Information, capacity: 256));
using var owner = Transport.Prepare(hub, driver, new TransportOptions(events: log));
if (owner.Transport.TryTakeLogReader(out var reader))
{
    var events = new LogEvent[32];
    int count = reader.Read(events);
}
```

Each transport has one reader. Read on the hub owner thread until the transport ends. `LostEvents` counts unread entries overwritten when the log fills.

`netstandard2.1` · [Typeport.Duplex.EventLog.Sources](https://github.com/ayecue/typeport/blob/main/docs/releasing.md#source-packages)
