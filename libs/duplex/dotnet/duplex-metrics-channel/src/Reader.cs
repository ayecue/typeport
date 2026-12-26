#nullable enable
using Typeport.Duplex.Internal.Diagnostics.Channel;

namespace Typeport.Duplex.Diagnostics.Channel;

/// <summary>Does not retain the channel, and returns its last sample after it has closed.</summary>
public sealed class ChannelMetricsReader
{
    private readonly ChannelRecorder recorder;

    internal ChannelMetricsReader(ChannelRecorder recorder) => this.recorder = recorder;

    /// <summary>Distinguishes hubs even when one thread pumps several of them.</summary>
    public bool BelongsTo(Hub hub) => recorder.BelongsTo(hub);

    /// <summary>Requires the hub's owner until the channel has closed. Takes constant time.</summary>
    public ChannelMetrics Read() => recorder.Read(false);

    /// <summary>
    /// Also counts the streams that wait for credit, which takes time proportional to the active requests. Otherwise the
    /// same as <see cref="Read"/>.
    /// </summary>
    public ChannelMetrics ReadDetailed() => recorder.Read(true);
}
