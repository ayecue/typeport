using Typeport.Duplex.Integration;
using Typeport.Duplex.TestSupport;

namespace Typeport.Duplex.Diagnostics.Events.Tests.Support;

internal static class LogSetup
{
    internal static readonly VersionNumber ProtocolVersion = new(1, 0);

    internal static (IEventSink Sink, LogReader Reader) Create(
        LogSeverity minimum,
        int capacity = LogOptions.DefaultCapacity
    )
    {
        var transport = new QueuingDriver().CreateTransport(
            new Hub(() => 0),
            options: new(events: new EventLogCollector(new LogOptions(minimum, capacity)))
        );
        Assert.True(transport.TryTakeLogReader(out var reader));
        // The log references its transport weakly, and accepts events after it was collected.
        return (((IObservedTransport)transport).Events!, reader);
    }

    internal static LogEvent[] Read(LogReader reader)
    {
        var entries = new LogEvent[LogOptions.MaxCapacity];
        return entries[..reader.Read(entries)];
    }
}
