using Typeport.Duplex.Integration;
using Typeport.Duplex.TestSupport;
using Typeport.Duplex.TestSupport.Calculator.Client;

namespace Typeport.Duplex.Tests.Exchange;

internal static class StreamOrderSetup
{
    internal static Peers Connect()
    {
        var peers = new Peers(new Hub(), new Handlers(), new ChannelOptions { StreamWindow = 2 });
        peers.Connect();
        peers.Caller.Remote = null;
        return peers;
    }

    internal static void ReceiveItems(Peers peers, ErrorCode? reason)
    {
        peers.Caller.Transport.Receive(
            TestFrames.Encode(
                Calculation.Definition.ChannelId,
                Role.Provider,
                peers.UserChannel.Connection!.Value,
                (_, frames) =>
                {
                    frames.WriteSegment(
                        FrameKind.ResponseStart,
                        0,
                        body => CountCodec.ResponseStartOperations.WriteValue(Phase.Active, body)
                    );
                    foreach (var item in new[] { 7u, 8u })
                        frames.WriteSegment(
                            FrameKind.ResponseItem,
                            0,
                            body => CountCodec.ResponseItemOperations.WriteValue(item, body)
                        );
                    if (reason == ErrorCode.ClosedChannel)
                        frames.WriteControl(new Control(FrameKind.Close) { Reason = reason.Value });
                    else if (reason != null)
                        frames.WriteRejection(0, reason.Value, null);
                }
            )
        );
        peers.Hub.RunReadyWork();
    }
}
