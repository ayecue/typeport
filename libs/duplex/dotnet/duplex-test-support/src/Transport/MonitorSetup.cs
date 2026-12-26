using Typeport.Duplex.Diagnostics.Channel;
using Typeport.Duplex.Diagnostics.Events;
using Typeport.Duplex.Diagnostics.Network;

namespace Typeport.Duplex.TestSupport;

internal static class MonitorSetup
{
    /// <summary>Collects the metrics of the transport and the events of it and its channels.</summary>
    public static TransportOptions Options { get; } = CreateOptions(hasMetrics: true, hasLog: true);

    public static TransportOptions CreateOptions(bool hasMetrics, bool hasLog) =>
        new(
            hasMetrics ? TransportMetricsCollector.Instance : null,
            hasLog ? new EventLogCollector(new LogOptions(LogSeverity.Information)) : null
        );

    /// <summary>Every nonempty selection of transport metrics, channel metrics and the log.</summary>
    public static TheoryData<bool, bool, bool> GetSelections()
    {
        var selections = new TheoryData<bool, bool, bool>();
        for (var mask = 1; mask < 8; mask++)
            selections.Add((mask & 1) != 0, (mask & 2) != 0, (mask & 4) != 0);
        return selections;
    }

    public static ChannelMetrics ReadDetailed(DuplexChannel channel)
    {
        if (!channel.TryGetMetrics(out var reader))
            throw new InvalidOperationException("The channel collects no metrics.");
        return reader.ReadDetailed();
    }

    /// <summary>Takes the only log reader, so a test can call it once per transport.</summary>
    public static LogEvent[] TakeEvents(Transport transport)
    {
        if (!transport.TryTakeLogReader(out var log))
            throw new InvalidOperationException("The transport has no log reader left.");
        var entries = new LogEvent[LogOptions.MaxCapacity];
        return entries[..log.Read(entries)];
    }
}
