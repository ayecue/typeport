using Typeport.Duplex.Diagnostics.Channel;
using Typeport.Duplex.Tests.Exchange;
using Typeport.Duplex.TestSupport;

namespace Typeport.Duplex.Tests.Support;

public abstract class RequestGaugeSetup
{
    private protected const long FullQueue = 1 << 24;

    private protected readonly Handlers handlers = new();
    private protected readonly Hub hub;
    private protected long now;

    private protected RequestGaugeSetup() => hub = new Hub(() => now);

    private protected Peers CreatePeers(ChannelOptions? options = null) =>
        new(hub, handlers, options, MonitorSetup.Options, ChannelMetricsCollector.Instance);

    private protected static int? ReadWaiting(Peers peers) =>
        MonitorSetup.ReadDetailed(peers.UserChannel).Gauges!.Value.WaitingForCredit;

    private protected static void AssertRequests(DuplexChannel channel, int outbound, int inbound)
    {
        var gauges = MonitorSetup.ReadDetailed(channel).Gauges!.Value;
        Assert.Equal(outbound, gauges.OutboundRequests);
        Assert.Equal(inbound, gauges.InboundRequests);
    }
}
