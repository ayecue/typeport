using Typeport.Duplex.Diagnostics.Channel;
using Typeport.Duplex.Integration;
using Typeport.Duplex.Tests.Exchange;
using Typeport.Duplex.TestSupport;
using Typeport.Duplex.TestSupport.Calculator.Client;
using BinaryWriter = Typeport.Typecast.Binary.Write.BinaryWriter;

namespace Typeport.Duplex.Tests.Support;

internal sealed class RequestOverloadSetup
{
    // Both fit every frame of their test except the large number.
    internal const long MaxStreamMessage = 5;
    internal const long MaxResponseMessage = 8;
    internal const long LargeItem = 1_000_000;

    internal readonly Handlers handlers = new();

    internal static byte[] Encode(Peers peers, Action<BinaryWriter, FrameEncoder> write) =>
        TestFrames.Encode(
            Calculation.Definition.ChannelId,
            Role.Provider,
            peers.UserChannel.Connection!.Value,
            write
        );

    internal Peers Connect(ChannelOptions options)
    {
        var peers = new Peers(
            new Hub(() => 0),
            handlers,
            options,
            observer: ChannelMetricsCollector.Instance
        );
        peers.Connect();
        return peers;
    }

    internal static void AssertCounts(Peers peers, long client, long provider)
    {
        Assert.Equal(client, MonitorSetup.ReadDetailed(peers.UserChannel).Counters.OverloadReturns);
        Assert.Equal(
            provider,
            MonitorSetup.ReadDetailed(peers.Calculator).Counters.OverloadReturns
        );
    }
}
