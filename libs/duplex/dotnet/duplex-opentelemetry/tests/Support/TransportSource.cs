using System.Runtime.CompilerServices;
using Typeport.Duplex.Diagnostics.Events;
using Typeport.Duplex.Diagnostics.Network;
using Typeport.Duplex.Integration;

namespace Typeport.Duplex.OpenTelemetry.Tests.Support;

internal sealed class TransportSource : IObservedTransport, IGaugeSource<TransportOccupancy>
{
    public TransportSource(bool tracked = true, int capacity = 16)
    {
        var gauges = new GaugeAccess<TransportOccupancy>(this, new Hub());
        ITransportObserverFactory metrics = TransportMetricsCollector.Instance;
        IEventSinkFactory log = new EventLogCollector(new(LogSeverity.Information, capacity));
        Observer = metrics.Create(gauges, tracked, tracked);
        Events = log.Create(gauges.Owner);
        Assert.True(this.TryGetMetrics(out var reader));
        Reader = reader;
        Occupancy = new(7, 8, tracked ? true : null, true, false, 9, 10);
    }

    public TransportOccupancy Occupancy { get; set; }
    public ITransportObserver Observer { get; }
    public IEventSink Events { get; }
    public TransportMetricsReader Reader { get; }

    public TransportOccupancy ReadGauges(bool isDetailed) => Occupancy;

    [MethodImpl(MethodImplOptions.NoInlining)]
    public static TransportMetricsReader CreateDetachedReader(DuplexTelemetry telemetry)
    {
        var source = new TransportSource();
        source.Observer.RecordReceived(17);
        telemetry.Record(source.Reader);
        return source.Reader;
    }
}
