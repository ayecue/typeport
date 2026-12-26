using Typeport.Duplex.Diagnostics.Channel;

namespace Typeport.Duplex.Example.Export;

public readonly struct ChannelSample
{
    internal ChannelSample(int id, in MetricsDelta<ChannelMetrics> metrics)
    {
        Id = id;
        Metrics = metrics;
    }

    /// <summary>Assigned by the sampler.</summary>
    public int Id { get; }

    public MetricsDelta<ChannelMetrics> Metrics { get; }
}
