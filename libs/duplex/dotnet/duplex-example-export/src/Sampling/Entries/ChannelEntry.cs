using Typeport.Duplex.Diagnostics.Channel;

namespace Typeport.Duplex.Example.Export;

internal sealed class ChannelEntry : ISampledEntry
{
    private readonly int id;
    private readonly ChannelMetricsReader metrics;
    private ChannelMetrics? previous;
    private long previousTime;

    public ChannelEntry(int id, ChannelMetricsReader metrics)
    {
        this.id = id;
        this.metrics = metrics;
    }

    public bool IsDrained =>
        previous?.Phase == ChannelPhase.Ended || previous?.Phase == ChannelPhase.Detached;

    public void Capture(ExportBatch batch, long time)
    {
        var current = metrics.Read();
        batch.Add(id, new MetricsDelta<ChannelMetrics>(current, previous, time - previousTime));
        previous = current;
        previousTime = time;
    }
}
