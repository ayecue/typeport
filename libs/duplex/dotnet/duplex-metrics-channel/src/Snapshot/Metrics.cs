#nullable enable
namespace Typeport.Duplex.Diagnostics.Channel;

/// <summary>An immutable sample that references no live object.</summary>
public readonly struct ChannelMetrics
{
    internal ChannelMetrics(
        ChannelPhase phase,
        in ChannelCounters counters,
        ChannelGauges? gauges,
        ErrorCode? closeReason
    )
    {
        Phase = phase;
        Counters = counters;
        Gauges = gauges;
        CloseReason = closeReason;
    }

    public ChannelPhase Phase { get; }

    public ChannelCounters Counters { get; }

    /// <summary>Null if the channel was collected before it closed.</summary>
    public ChannelGauges? Gauges { get; }

    public ErrorCode? CloseReason { get; }
}
