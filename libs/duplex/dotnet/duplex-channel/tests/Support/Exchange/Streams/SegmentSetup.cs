using Typeport.Duplex.Integration;
using Typeport.Duplex.TestSupport;
using Typeport.Duplex.TestSupport.Calculator.Client;
using BinaryWriter = Typeport.Typecast.Binary.Write.BinaryWriter;

namespace Typeport.Duplex.Tests.Exchange;

public abstract class SegmentSetup
{
    private protected const int MaxMessage = 12;
    private protected readonly Peers peers = new(
        new Hub(),
        new Handlers(),
        new ChannelOptions { MaxMessage = MaxMessage }
    );

    private protected SegmentSetup()
    {
        peers.Connect();
        peers.Caller.Remote = null;
    }

    private protected Task<long> CallAdd() =>
        peers.UserChannel.AddAsync(new Add(1, 2), TestContext.Current.CancellationToken);

    private protected void Receive(
        Action<BinaryWriter, FrameEncoder> write,
        Role from = Role.Provider
    )
    {
        var peer = from == Role.Provider ? peers.Caller : peers.Receiver;
        peer.Transport.Receive(
            TestFrames.Encode(
                Calculation.Definition.ChannelId,
                from,
                peers.UserChannel.Connection!.Value,
                write
            )
        );
        peers.Hub.RunReadyWork();
    }

    private protected static void WriteResult(FrameEncoder frames, uint id) =>
        frames.WriteSegment(
            FrameKind.ResponseEnd,
            id,
            body => AddCodec.ResponseEndOperations.WriteValue(3L, body)
        );
}
