using Typeport.Duplex.TestSupport;
using Typeport.Duplex.TestSupport.Calculator.Client;

namespace Typeport.Duplex.Tests.Exchange;

public class AdmissionTests
{
    [Fact]
    public void should_keep_the_endpoint_until_the_deferred_rejection_limit_close_can_commit()
    {
        var peers = new Peers(new Hub(), new Handlers());
        peers.Connect();
        var driver = peers.Receiver;
        driver.Remote = null;
        driver.QueuedBytes = 1 << 24;
        var connection = peers.Calculator.Connection!.Value;
        var events = new List<string>();
        peers.Calculator.OnEnd += reason => events.Add($"end:{reason}");
        peers.Calculator.OnClose += reason => events.Add($"close:{reason}");
        driver.Transport.Receive(
            TestFrames.Encode(
                Calculation.Definition.ChannelId,
                Role.Client,
                connection,
                (_, encoder) =>
                {
                    // Unknown requests are rejected immediately, even when dispatch is blocked.
                    for (uint id = 0; id < 16_384; id++)
                        encoder.WriteEncodedMessage(100, id, []);
                }
            )
        );
        Assert.Null(peers.Calculator.CloseReason);
        driver.Transport.Receive(
            TestFrames.Encode(
                Calculation.Definition.ChannelId,
                Role.Client,
                connection,
                (_, encoder) => encoder.WriteEncodedMessage(100, 16_384, [])
            )
        );
        Assert.Equal(ErrorCode.Overload, peers.Calculator.CloseReason);
        Assert.Equal(["end:Overload"], events);
        Assert.NotNull(
            driver.Transport.Endpoints.Find(Calculation.Definition.ChannelId, Role.Provider)
        );
        driver.QueuedBytes = 0;
        driver.Transport.ResumeWrites();
        peers.Hub.RunReadyWork();
        Assert.Equal(["Close(Overload)"], driver.Frames);
        Assert.Equal(["end:Overload", "close:Overload"], events);
        Assert.Null(
            driver.Transport.Endpoints.Find(Calculation.Definition.ChannelId, Role.Provider)
        );
    }

    [Fact]
    public void should_deliver_the_earlier_notification_but_skip_the_request_after_close()
    {
        var handlers = new Handlers();
        var peers = new Peers(new Hub(), handlers);
        peers.Connect();
        var driver = peers.Receiver;
        peers.Calculator.OnEnd += _ => handlers.Events.Add("end");
        driver.Transport.Receive(
            TestFrames.Encode(
                Calculation.Definition.ChannelId,
                Role.Client,
                peers.Calculator.Connection!.Value,
                (_, encoder) =>
                {
                    encoder.WriteMessage(
                        Log.MessageType.Id,
                        null,
                        writer => LogCodec.Write(writer, new Log("before"))
                    );
                    encoder.WriteMessage(
                        Add.MessageType.Id,
                        0,
                        writer => AddCodec.Write(writer, new Add(1, 2))
                    );
                    encoder.WriteControl(
                        new Integration.Control(FrameKind.Close)
                        {
                            Reason = ErrorCode.ClosedChannel,
                        }
                    );
                }
            )
        );
        peers.Hub.RunReadyWork();
        Assert.Equal(["before", "end"], handlers.Events);
        Assert.Null(peers.Calculator.Connection);
        Assert.Equal(["Listen"], driver.Frames);
    }

    [Fact]
    public async Task should_defer_unary_handlers_until_driver_capacity_returns()
    {
        long now = 0;
        var handlers = new Handlers();
        var peers = new Peers(new Hub(() => now), handlers);
        peers.Connect();
        var driver = peers.Receiver;
        driver.QueuedBytes = 1 << 24;
        var add = peers.UserChannel.AddAsync(new Add(1, 2), TestContext.Current.CancellationToken);
        peers.Hub.RunReadyWork();
        Assert.Empty(handlers.Events);
        Assert.False(add.IsCompleted);
        now = 1000;
        peers.Hub.RunReadyWork();
        Assert.Empty(handlers.Events);
        driver.QueuedBytes = 0;
        driver.Transport.ResumeWrites();
        peers.Hub.RunReadyWork();
        Assert.True(add.IsCompleted);
        Assert.Equal(["add"], handlers.Events);
        Assert.Equal(3, await add);
    }

    [Fact]
    public async Task should_cancel_a_quiet_upload_on_its_deadline()
    {
        long now = 0;
        var peers = new Peers(new Hub(() => now), new Handlers());
        peers.Connect();
        peers.Caller.Remote = null;
        using var sum = peers.UserChannel.Sum(new Sum(), TestContext.Current.CancellationToken);
        peers.Hub.RunReadyWork();
        now = 999;
        await sum.Writer.WriteAsync(3);
        now = 1000;
        peers.Hub.RunReadyWork();
        Assert.False(sum.Result.IsCompleted);
        now = 1999;
        peers.Hub.RunReadyWork();
        Assert.Contains("Cancel(id 0)", peers.Caller.Frames);
        Assert.Equal(
            ErrorCode.Timeout,
            (await Assert.ThrowsAsync<ChannelException>(() => sum.Result)).Code
        );
    }
}
