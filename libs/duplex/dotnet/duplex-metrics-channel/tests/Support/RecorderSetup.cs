using Typeport.Duplex.Integration;

namespace Typeport.Duplex.Diagnostics.Channel.Tests.Support;

/// <summary>Finds the recorder like the collector does, without a channel behind it.</summary>
internal sealed class RecorderSetup : IObservedChannel, IGaugeSource<ChannelOccupancy>
{
    public RecorderSetup()
    {
        IChannelObserverFactory factory = ChannelMetricsCollector.Instance;
        Observer = factory.Create(new GaugeAccess<ChannelOccupancy>(this, new Hub(() => 0)));
    }

    public IChannelObserver Observer { get; }

    public ChannelMetricsReader Reader
    {
        get
        {
            Assert.True(this.TryGetMetrics(out var reader));
            return reader;
        }
    }

    public ChannelOccupancy ReadGauges(bool isDetailed) =>
        new(HandshakeState.Success, 1, 2, 3, isDetailed ? 4 : null);
}
