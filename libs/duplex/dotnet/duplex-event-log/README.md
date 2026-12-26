# Typeport.Duplex.EventLog

Optional bounded log of the events of a Typeport Duplex transport and its channels.

```csharp
using Typeport.Duplex;
using Typeport.Duplex.Diagnostics.Events;

var log = new EventLogCollector(new LogOptions(LogSeverity.Information, capacity: 256));
var owner = Transport.Prepare(hub, driver, new TransportOptions(events: log));
if (owner.Transport.TryTakeLogReader(out var reader))
{
    var events = new LogEvent[32];
    int count = reader.Read(events);
}
```

Transports can share the options; each has its own log and a single reader. Once the log is full, new events replace the
oldest unread ones, which `LostEvents` counts. Events contain no payloads, request IDs, connection numbers, or text from
the peer. Read on the hub's owner until the transport has ended.

It targets `netstandard2.1` and references only `Typeport.Duplex.Transport`. Without it, the runtime records nothing. It
works with or without the other collectors: `Typeport.Duplex.Metrics.Transport` and `Typeport.Duplex.Metrics.Channel`.

`Typeport.Duplex.EventLog.Sources` contains the same library as C# sources, for projects that
compile it into their own assembly, such as Unity plugins.
