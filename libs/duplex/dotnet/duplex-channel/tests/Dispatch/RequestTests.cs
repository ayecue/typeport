using Typeport.Duplex.Tests.Exchange;
using Typeport.Duplex.TestSupport;
using Typeport.Duplex.TestSupport.Calculator.Client;

namespace Typeport.Duplex.Tests.Dispatch;

public class RequestTests
{
    [Theory]
    [InlineData(true)]
    [InlineData(false)]
    public void should_dispatch_a_reused_request_id_only_at_its_new_position(bool blocked)
    {
        var handlers = new Handlers();
        var peers = new Peers(TransportSetup.CreateHub(() => 0), handlers);
        peers.Connect();
        var receiver = peers.Receiver;
        receiver.Remote = null;
        var connection = peers.Calculator.Connection!.Value;
        receiver.OnCapacity = () =>
        {
            receiver.Transport.Receive(
                TestFrames.Encode(
                    Calculation.Definition.ChannelId,
                    Role.Client,
                    connection,
                    (_, frames) =>
                    {
                        frames.WriteCancel(7);
                        frames.WriteMessage(
                            Add.MessageType.Id,
                            7,
                            writer => AddCodec.Write(writer, new Add(4, 5))
                        );
                    }
                )
            );
            if (blocked)
                receiver.QueuedBytes = 1 << 24;
        };
        receiver.Transport.Receive(
            TestFrames.Encode(
                Calculation.Definition.ChannelId,
                Role.Client,
                connection,
                (_, frames) =>
                {
                    frames.WriteMessage(
                        Add.MessageType.Id,
                        7,
                        writer => AddCodec.Write(writer, new Add(1, 2))
                    );
                    frames.WriteMessage(
                        Log.MessageType.Id,
                        null,
                        writer => LogCodec.Write(writer, new Log("between"))
                    );
                }
            )
        );
        if (blocked)
        {
            Assert.Equal(["between"], handlers.Events);
            receiver.QueuedBytes = 0;
            receiver.Transport.ResumeWrites();
        }
        peers.Hub.RunReadyWork();
        Assert.Equal(["between", "add"], handlers.Events);
        Assert.Collection(
            receiver.Frames,
            frame => Assert.StartsWith("Failure(id 7, Cancellation", frame),
            frame => Assert.StartsWith("ResponseEnd(id 7,", frame)
        );
    }
}
