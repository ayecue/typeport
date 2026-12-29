#nullable enable
using System.Diagnostics.CodeAnalysis;
using Typeport.Duplex.Integration;
using Typeport.Duplex.Internal.Diagnostics.Channel;

namespace Typeport.Duplex.Diagnostics.Channel;

/// <summary>
/// Collects the metrics of each channel whose <see cref="ChannelOptions"/> contain it. Stateless, so any number of
/// channels can share it.
/// </summary>
public sealed class ChannelMetricsCollector : IChannelObserverFactory
{
    private ChannelMetricsCollector() { }

    public static ChannelMetricsCollector Instance { get; } = new();

    IChannelObserver IChannelObserverFactory.Create(GaugeAccess<ChannelOccupancy> gauges) =>
        new ChannelRecorder(gauges);
}

public static class ChannelMetricsExtensions
{
    /// <summary>Returns false unless the options of the channel contain the collector.</summary>
    public static bool TryGetMetrics(
        this IObservedChannel channel,
        [NotNullWhen(true)] out ChannelMetricsReader? reader
    )
    {
        reader = (channel.Observer as ChannelRecorder)?.Reader;
        return reader != null;
    }
}
