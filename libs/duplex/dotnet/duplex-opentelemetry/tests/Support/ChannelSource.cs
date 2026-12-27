using Typeport.Duplex.Diagnostics.Channel;
using Typeport.Duplex.Integration;

namespace Typeport.Duplex.OpenTelemetry.Tests.Support;

internal sealed class ChannelSource : IObservedChannel, IGaugeSource<ChannelOccupancy>
{
    public ChannelSource()
    {
        IChannelObserverFactory factory = ChannelMetricsCollector.Instance;
        Observer = factory.Create(new GaugeAccess<ChannelOccupancy>(this, new Hub()));
        Assert.True(this.TryGetMetrics(out var reader));
        Reader = reader;
    }

    public IChannelObserver Observer { get; }
    public ChannelMetricsReader Reader { get; }

    public ChannelOccupancy ReadGauges(bool isDetailed) =>
        new(HandshakeState.Success, 2, 3, 4, isDetailed ? 5 : null);
}
