using Typeport.Duplex.Diagnostics.Channel;
using Typeport.Duplex.Integration;
using Typeport.Duplex.Tests.Exchange;
using Typeport.Duplex.TestSupport;
using Typeport.Duplex.TestSupport.Calculator.Client;
using BinaryWriter = Typeport.Typecast.Binary.Write.BinaryWriter;

namespace Typeport.Duplex.Tests.Support;

public abstract class RequestOverloadSetup
{
    // Both fit every frame of their test except the large number.
    private protected const long MaxStreamMessage = 5;
    private protected const long MaxResponseMessage = 8;
    private protected const long LargeItem = 1_000_000;

    private protected readonly Handlers handlers = new();

    private protected static byte[] Encode(Peers peers, Action<BinaryWriter, FrameEncoder> write) =>
        TestFrames.Encode(
            Calculation.Definition.ChannelId,
            Role.Provider,
            peers.UserChannel.Connection!.Value,
            write
        );

    private protected Peers Connect(ChannelOptions options)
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

    private protected static void AssertCounts(Peers peers, long client, long provider)
    {
        Assert.Equal(client, MonitorSetup.ReadDetailed(peers.UserChannel).Counters.OverloadReturns);
        Assert.Equal(
            provider,
            MonitorSetup.ReadDetailed(peers.Calculator).Counters.OverloadReturns
        );
    }
}
