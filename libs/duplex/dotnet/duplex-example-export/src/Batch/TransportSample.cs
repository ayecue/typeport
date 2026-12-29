using Typeport.Duplex.Diagnostics.Events;
using Typeport.Duplex.Diagnostics.Network;

namespace Typeport.Duplex.Example.Export;

public readonly struct TransportSample
{
    internal TransportSample(
        int id,
        in MetricsDelta<TransportMetrics>? metrics,
        LogReader? log,
        int firstEvent,
        int eventCount
    )
    {
        Id = id;
        Metrics = metrics;
        LostEvents = log?.LostEvents;
        EndReason = log?.EndReason ?? metrics?.Current.EndReason;
        Failure = log?.Failure ?? metrics?.Current.Failure;
        FirstEvent = firstEvent;
        EventCount = eventCount;
    }

    /// <summary>Assigned by the sampler.</summary>
    public int Id { get; }

    /// <summary>Null if the transport's options do not enable metrics.</summary>
    public MetricsDelta<TransportMetrics>? Metrics { get; }

    /// <summary>Null if logging is disabled or another reader owns the log.</summary>
    public long? LostEvents { get; }

    public ErrorCode? EndReason { get; }

    public FailureCategory? Failure { get; }

    internal int FirstEvent { get; }

    internal int EventCount { get; }
}
