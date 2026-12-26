namespace Typeport.Duplex.Example.Export;

/// <summary>A sample with the one before it, so that a rate needs no state on the worker.</summary>
public readonly struct MetricsDelta<TMetrics>
    where TMetrics : struct
{
    internal MetricsDelta(in TMetrics current, in TMetrics? previous, long elapsedMilliseconds)
    {
        Current = current;
        Previous = previous;
        ElapsedMilliseconds = elapsedMilliseconds;
    }

    public TMetrics Current { get; }

    /// <summary>Null in the first sample. The worker may have failed to export it.</summary>
    public TMetrics? Previous { get; }

    public long ElapsedMilliseconds { get; }
}
