using Typeport.Duplex.Integration;

namespace Typeport.Duplex.Diagnostics.Network.Tests.Support;

/// <summary>Finds the recorder like the collector does, without a transport behind it.</summary>
internal sealed class RecorderSetup : IObservedTransport
{
    public RecorderSetup(bool tracksCompletion, bool reportsFailures)
    {
        ITransportObserverFactory factory = TransportMetricsCollector.Instance;
        Observer = factory.Create(
            new GaugeAccess<TransportOccupancy>(Source, new Hub(() => 0)),
            tracksCompletion,
            reportsFailures
        );
    }

    public GaugeSource Source { get; } = new();

    public ITransportObserver Observer { get; }

    public IEventSink? Events => null;

    public TransportMetricsReader Reader
    {
        get
        {
            Assert.True(this.TryGetMetrics(out var reader));
            return reader;
        }
    }

    public void BeginEnd(FailureCategory? failure) =>
        Observer.BeginEnd(ErrorCode.ConnectionLoss, failure, Source.ReadGauges(true));
}
