using Typeport.Duplex.Diagnostics.Channel;
using Typeport.Duplex.Tests.Exchange;
using Typeport.Duplex.TestSupport;

namespace Typeport.Duplex.Tests.Support;

internal sealed class RequestGaugeSetup
{
    internal const long FullQueue = 1 << 24;

    internal readonly Handlers handlers = new();
    internal readonly Hub hub;
    internal long now;

    internal RequestGaugeSetup() => hub = new Hub(() => now);

    internal Peers CreatePeers(ChannelOptions? options = null) =>
        new(hub, handlers, options, MonitorSetup.Options, ChannelMetricsCollector.Instance);

    internal static int? ReadWaiting(Peers peers) =>
        MonitorSetup.ReadDetailed(peers.UserChannel).Gauges!.Value.AwaitingCredit;

    internal static void AssertRequests(DuplexChannel channel, int outbound, int inbound)
    {
        var gauges = MonitorSetup.ReadDetailed(channel).Gauges!.Value;
        Assert.Equal(outbound, gauges.OutboundRequests);
        Assert.Equal(inbound, gauges.InboundRequests);
    }
}
