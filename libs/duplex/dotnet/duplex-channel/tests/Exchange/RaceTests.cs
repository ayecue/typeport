using Typeport.Duplex.TestSupport;
using Typeport.Duplex.TestSupport.Calculator.Client;
using static Typeport.Duplex.Tests.Exchange.RequestSetup;

namespace Typeport.Duplex.Tests.Exchange;

public class RaceTests
{
    [Fact]
    public void should_skip_the_handler_if_cancelled_during_the_initial_credit_grant()
    {
        var handlers = new Handlers();
        var peers = new Peers(new Hub(), handlers);
        peers.Connect();
        var handled = false;
        handlers.OnSum = _ =>
        {
            handled = true;
            return new ValueTask<long>(1);
        };
        peers.Receiver.OnCapacity = () => SendCancel(peers);
        using var call = peers.UserChannel.Sum(new Sum(), Token);
        peers.Hub.RunReadyWork();
        Assert.False(handled);
        Assert.StartsWith("Failure(id 0, Cancellation", Assert.Single(peers.Receiver.Frames));
        Assert.True(call.Result.IsFaulted);
    }

    [Fact]
    public async Task should_ignore_a_cancel_during_terminal_submission()
    {
        var peers = new Peers(new Hub(), new Handlers());
        peers.Connect();
        peers.Receiver.OnSend = () =>
        {
            peers.Receiver.OnSend = null;
            SendCancel(peers);
        };
        var add = peers.UserChannel.AddAsync(new Add(1, 2), Token);
        peers.Hub.RunReadyWork();
        Assert.StartsWith("ResponseEnd(id 0,", Assert.Single(peers.Receiver.Frames));
        Assert.Equal(3, await add);
    }

    [Fact]
    public async Task should_share_the_admission_limit_behind_a_fragment_even_after_cancellation()
    {
        var handlers = new Handlers();
        var peers = new Peers(new Hub(), handlers, new ChannelOptions { MaxIncoming = 1 });
        peers.Connect();
        var order = peers.Receiver.Transport.Order;
        var mark = order.Reserve();
        using var withdraw = new CancellationTokenSource();
        var queued = peers.UserChannel.AddAsync(new Add(1, 2), withdraw.Token);
        withdraw.Cancel();
        var overloaded = peers.UserChannel.AddAsync(new Add(2, 4), Token);
        peers.Hub.RunReadyWork();
        Assert.True(queued.IsCanceled);
        Assert.True(overloaded.IsFaulted);
        order.Release(mark);
        peers.Hub.RunReadyWork();
        peers.UserChannel.Send(new Log("accepted"));
        peers.Hub.RunReadyWork();
        Assert.Equal(["accepted"], handlers.Events);
        Assert.Equal(
            ErrorCode.Overload,
            (await Assert.ThrowsAsync<ChannelException>(() => overloaded)).Code
        );
    }

    [Fact]
    public async Task should_commit_deferred_credit_then_cancellation_then_rejection()
    {
        var peers = new Peers(new Hub(), new Handlers(), new ChannelOptions { StreamWindow = 2 });
        peers.Connect();
        peers.Caller.Remote = null;
        using var count = peers.UserChannel.Count(new Count(2), Token);
        using var withdraw = new CancellationTokenSource();
        var add = peers.UserChannel.AddAsync(new Add(1, 2), withdraw.Token);
        peers.Hub.RunReadyWork();
        var caller = peers.Caller;
        caller.Frames.Clear();
        caller.QueuedBytes = 1 << 24;
        caller.Transport.Receive(
            TestFrames.Encode(
                Calculation.Definition.ChannelId,
                Role.Provider,
                peers.UserChannel.Connection!.Value,
                (_, frames) =>
                {
                    frames.WriteEncodedMessage(100, 4, []);
                    frames.WriteSegment(
                        FrameKind.ResponseStart,
                        0,
                        body => CountCodec.ResponseStartOperations.WriteValue(Phase.Active, body)
                    );
                    frames.WriteSegment(
                        FrameKind.ResponseItem,
                        0,
                        body => CountCodec.ResponseItemOperations.WriteValue(1u, body)
                    );
                }
            )
        );
        withdraw.Cancel();
        Assert.True(add.IsCanceled);
        peers.Hub.RunReadyWork();
        Assert.Equal(1u, (await count.ReadAsync()).Value);
        caller.QueuedBytes = 0;
        caller.Transport.ResumeWrites();
        peers.Hub.RunReadyWork();
        Assert.Equal(
            ["ResponseCredit(id 0, count 1)", "Cancel(id 1)", "Failure(id 4, UnhandledMessage, )"],
            caller.Frames
        );
    }

    [Theory]
    [InlineData(FrameKind.ResponseEnd, false)]
    [InlineData(FrameKind.Failure, false)]
    [InlineData(FrameKind.ResponseStart, true)]
    [InlineData(FrameKind.ResponseItem, true)]
    public async Task should_cancel_only_nonterminal_oversized_responses(
        FrameKind kind,
        bool cancel
    )
    {
        var peers = new Peers(new Hub(), new Handlers(), new ChannelOptions { MaxMessage = 12 });
        peers.Connect();
        peers.Caller.Remote = null;
        using var count = peers.UserChannel.Count(new Count(1), Token);
        peers.Hub.RunReadyWork();
        peers.Caller.Transport.Receive(
            TestFrames.Encode(
                Calculation.Definition.ChannelId,
                Role.Provider,
                peers.UserChannel.Connection!.Value,
                (writer, frames) =>
                    TestFrames.WriteRawFrame(writer, frames, (uint)kind, new byte[16])
            )
        );
        peers.Hub.RunReadyWork();
        Assert.Equal(cancel, peers.Caller.Frames.Contains("Cancel(id 0)"));
        Assert.True(count.Result.IsFaulted);
        Assert.Equal(
            ErrorCode.Overload,
            (await Assert.ThrowsAsync<ChannelException>(() => count.Result)).Code
        );
    }
}
