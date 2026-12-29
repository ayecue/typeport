using Typeport.Duplex.Integration;
using Typeport.Duplex.TestSupport;
using Typeport.Duplex.TestSupport.Calculator.Client;
using static Typeport.Duplex.Tests.Exchange.RequestSetup;

namespace Typeport.Duplex.Tests.Exchange;

using Provider = Typeport.Duplex.TestSupport.Calculator.Provider;

public class LifetimeTests
{
    [Theory]
    [InlineData(true)]
    [InlineData(false)]
    public void should_reject_a_cancelled_request_once_before_reusing_its_id(bool block)
    {
        var handlers = new Handlers();
        var peers = new Peers(new Hub(), handlers);
        peers.Connect();
        var driver = peers.Receiver;
        if (block)
            driver.QueuedBytes = 1 << 24;
        driver.Transport.Receive(
            TestFrames.Encode(
                Calculation.Definition.ChannelId,
                Role.Client,
                peers.Calculator.Connection!.Value,
                (_, encoder) =>
                {
                    encoder.WriteEncodedMessage(Sum.MessageType.Id, 0, []);
                    encoder.WriteCancel(0);
                    encoder.WriteCancel(0);
                    encoder.WriteMessage(
                        Add.MessageType.Id,
                        0,
                        body => AddCodec.Write(body, new Add(1, 2))
                    );
                }
            )
        );
        if (block)
        {
            Assert.Empty(handlers.Events);
            driver.QueuedBytes = 0;
            driver.Transport.ResumeWrites();
        }
        peers.Hub.RunReadyWork();
        Assert.Equal(["add"], handlers.Events);
        Assert.Collection(
            driver.Frames,
            frame => Assert.StartsWith("Failure(id 0, Cancellation", frame),
            frame => Assert.StartsWith("ResponseEnd(id 0,", frame)
        );
    }

    [Fact]
    public async Task should_drop_a_deferred_cancel_when_the_outcome_arrives()
    {
        var peers = new Peers(new Hub(), new Handlers(), new ChannelOptions { MaxPending = 1 });
        peers.Connect();
        peers.Caller.Remote = null;
        using var cancel = new CancellationTokenSource();
        var first = peers.UserChannel.AddAsync(new Add(1, 2), cancel.Token);
        peers.Hub.RunReadyWork();
        peers.Caller.QueuedBytes = 1 << 24;
        cancel.Cancel();
        Assert.True(first.IsCanceled);
        var excess = peers.UserChannel.AddAsync(new Add(1, 2), Token);
        peers.Caller.Transport.Receive(
            TestFrames.Encode(
                Calculation.Definition.ChannelId,
                Role.Provider,
                peers.UserChannel.Connection!.Value,
                (_, encoder) => encoder.WriteRejection(0, ErrorCode.Cancellation, null)
            )
        );
        peers.Caller.QueuedBytes = 0;
        peers.Caller.Transport.ResumeWrites();
        var next = peers.UserChannel.AddAsync(new Add(2, 4), Token);
        peers.Hub.RunReadyWork();
        Assert.False(next.IsCompleted);
        Assert.Equal(2, peers.Caller.Frames.Count);
        Assert.StartsWith("Message(type 1, id 0,", peers.Caller.Frames[1]);
        peers.Caller.Transport.Receive(
            TestFrames.Encode(
                Calculation.Definition.ChannelId,
                Role.Provider,
                peers.UserChannel.Connection!.Value,
                (_, encoder) =>
                    encoder.WriteSegment(
                        FrameKind.ResponseEnd,
                        0,
                        body => AddCodec.ResponseEndOperations.WriteValue(6L, body)
                    )
            )
        );
        peers.Hub.RunReadyWork();
        Assert.True(next.IsCompleted);
        Assert.DoesNotContain("Cancel(id 0)", peers.Caller.Frames);
        Assert.Equal(
            ErrorCode.Overload,
            (await Assert.ThrowsAsync<ChannelException>(() => excess)).Code
        );
        Assert.Equal(6, await next);
    }

    [Fact]
    public async Task should_settle_an_earlier_reply_before_the_peer_end()
    {
        var handlers = new Handlers();
        var peers = new Peers(new Hub(), handlers);
        peers.Connect();
        peers.Receiver.Remote = null;
        var confirm = peers.Calculator.ConfirmAsync(new Provider.Confirm("continue?"), Token);
        var order = handlers.Events;
        peers.Calculator.OnEnd += _ =>
            order.Add(confirm.IsCompletedSuccessfully ? "end" : "early end");
        peers.Receiver.Transport.Receive(
            TestFrames.Encode(
                Calculation.Definition.ChannelId,
                Role.Client,
                peers.Calculator.Connection!.Value,
                (_, encoder) =>
                {
                    encoder.WriteMessage(
                        Log.MessageType.Id,
                        null,
                        writer => LogCodec.Write(writer, new Log("first"))
                    );
                    encoder.WriteSegment(
                        FrameKind.ResponseEnd,
                        0,
                        body => ConfirmCodec.ResponseEndOperations.WriteValue(true, body)
                    );
                    encoder.WriteControl(
                        new Control(FrameKind.Close) { Reason = ErrorCode.Denial }
                    );
                }
            )
        );
        peers.Hub.RunReadyWork();
        Assert.Equal(["first", "end"], order);
        Assert.True(await confirm);
    }

    [Fact]
    public async Task should_cancel_disposed_uploads_while_waiting_for_credit_and_reject_overlap()
    {
        var peers = new Peers(new Hub(), new Handlers());
        peers.Connect();
        using var sum = peers.UserChannel.Sum(new Sum(), Token);
        await sum.Writer.WriteAsync(1);
        var blocked = sum.Writer.WriteAsync(2).AsTask();
        Assert.False(blocked.IsCompleted);
        var overlap = sum.Writer.FinishAsync().AsTask();
        sum.Dispose();
        peers.Hub.RunReadyWork();
        Assert.True(blocked.IsCanceled);
        Assert.True(sum.Result.IsCanceled);
        await Assert.ThrowsAsync<InvalidOperationException>(() => overlap);
        Assert.Single(peers.Caller.Frames, frame => frame.StartsWith("Cancel("));
    }

    [Fact]
    public async Task should_settle_posted_reads_and_writes_on_forced_shutdown_without_another_turn()
    {
        var hub = new Hub();
        var peers = new Peers(hub, new Handlers());
        peers.Connect();
        using var sum = peers.UserChannel.Sum(new Sum(), Token);
        using var count = peers.UserChannel.Count(new Count(2), Token);
        var ready = new TaskCompletionSource(TaskCreationOptions.RunContinuationsAsynchronously);
        Task? write = null;
        Task? read = null;
        var worker = Task.Run(
            () =>
            {
                write = sum.Writer.WriteAsync(1).AsTask();
                read = count.ReadAsync().AsTask();
                ready.SetResult();
            },
            Token
        );
        Assert.True(SpinWait.SpinUntil(() => ready.Task.IsCompleted, TimeSpan.FromSeconds(5)));
        await hub.StopAsync(peers.Caller.Transport.Disconnect);
        await worker;
        Assert.True(write!.IsFaulted);
        Assert.True(read!.IsFaulted);
        Assert.Equal(
            ErrorCode.ConnectionLoss,
            (await Assert.ThrowsAsync<ChannelException>(() => read)).Code
        );
        Assert.Equal(
            ErrorCode.ConnectionLoss,
            (await Assert.ThrowsAsync<ChannelException>(() => write)).Code
        );
        Assert.True(sum.Result.IsFaulted);
        Assert.True(count.Result.IsFaulted);
    }
}
