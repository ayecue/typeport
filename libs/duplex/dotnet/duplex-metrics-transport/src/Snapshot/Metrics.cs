#nullable enable
namespace Typeport.Duplex.Diagnostics.Network;

/// <summary>An immutable sample that references no live object.</summary>
public readonly struct TransportMetrics
{
    internal TransportMetrics(
        TransportPhase phase,
        in TransportCounters counters,
        TransportGauges? gauges,
        ErrorCode? endReason,
        FailureCategory? failure
    )
    {
        Phase = phase;
        Counters = counters;
        Gauges = gauges;
        EndReason = endReason;
        Failure = failure;
    }

    public TransportPhase Phase { get; }

    public TransportCounters Counters { get; }

    /// <summary>Null if the transport was collected before its end.</summary>
    public TransportGauges? Gauges { get; }

    public ErrorCode? EndReason { get; }

    /// <summary>Null before the end and for an unknown cause.</summary>
    public FailureCategory? Failure { get; }
}
