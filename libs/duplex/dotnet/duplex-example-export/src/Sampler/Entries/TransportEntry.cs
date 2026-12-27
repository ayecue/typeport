using System;
using Typeport.Duplex.Diagnostics.Events;
using Typeport.Duplex.Diagnostics.Network;

namespace Typeport.Duplex.Example.Export;

/// <summary>References the transport weakly, like its readers.</summary>
internal sealed class TransportEntry : ISampledEntry
{
    private readonly int id;
    private readonly WeakReference<Transport> transport;
    private readonly TransportMetricsReader? metrics;
    private readonly LogReader? log;
    private TransportMetrics? previous;
    private long previousTime;

    public TransportEntry(
        int id,
        Transport transport,
        TransportMetricsReader? metrics,
        LogReader? log
    )
    {
        this.id = id;
        this.transport = new WeakReference<Transport>(transport);
        this.metrics = metrics;
        this.log = log;
    }

    public bool IsDrained { get; private set; }

    public int UnreadEvents => log?.UnreadCount ?? 0;

    public void Capture(ExportBatch batch, long time)
    {
        // Checked first: a transport collected during the capture still gets another one.
        var isFinished = !transport.TryGetTarget(out var target) || target.EndReason != null;
        MetricsDelta<TransportMetrics>? delta = null;
        if (metrics != null)
        {
            var current = metrics.Read();
            delta = new MetricsDelta<TransportMetrics>(current, previous, time - previousTime);
            previous = current;
            previousTime = time;
        }
        batch.Add(id, delta, log);
        IsDrained = isFinished && UnreadEvents == 0;
    }
}
