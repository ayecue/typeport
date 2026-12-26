using Typeport.Duplex.TestSupport.Calculator.Client;
using static Typeport.Duplex.Tests.Exchange.RequestSetup;

namespace Typeport.Duplex.Tests.Exchange;

public class CodecFailureTests : CodecFailureSetup
{
    [Fact]
    public async Task should_reject_a_request_when_initial_credit_triggers_a_callback_error()
    {
        var other = CreatePeers();
        other.UserChannel.OnClose += _ => throw error;
        var started = false;
        handlers.OnSum = _ =>
        {
            started = true;
            return new ValueTask<long>(0);
        };
        codec.OnDecode = name =>
        {
            if (name == "Sum")
                peers.Receiver.OnCapacity = () => other.UserChannel.Close();
        };
        using var request = peers.UserChannel.Sum(new Sum(), Token);

        Assert.Same(error, Assert.Throws<InvalidOperationException>(() => hub.RunReadyWork()));
        hub.RunReadyWork();

        Assert.False(started);
        Assert.True(request.Result.IsFaulted);
        var failure = await Assert.ThrowsAsync<ChannelException>(() => request.Result);
        Assert.Equal(ErrorCode.HandlerFailure, failure.Code);
        Assert.Equal(
            1,
            peers.Receiver.Frames.Count(frame => frame == "Failure(id 0, HandlerFailure, )")
        );
        Assert.DoesNotContain(peers.Receiver.Frames, frame => frame.StartsWith("MessageCredit("));
        var next = peers.UserChannel.AddAsync(new Add(1, 2), Token);
        hub.RunReadyWork();
        Assert.Equal(3, await next);
    }

    [Theory]
    [InlineData("Add", true)]
    [InlineData("Sum.MessageItem", true)]
    [InlineData("Add.ResponseEnd", false)]
    [InlineData("Divide.Failure", false)]
    [InlineData("Count.ResponseStart", false)]
    [InlineData("Count.ResponseItem", false)]
    public async Task should_propagate_the_error_of_a_close_during_decode(
        string payload,
        bool byProvider
    )
    {
        CloseOnDecode(payload, byProvider ? peers.Calculator : peers.UserChannel);
        var result = Start(payload);

        Assert.Same(error, Assert.Throws<InvalidOperationException>(() => hub.RunReadyWork()));
        hub.RunReadyWork();

        Assert.Empty(byProvider ? handlers.Events : []);
        Assert.DoesNotContain(
            peers.Receiver.Frames,
            frame => frame.StartsWith("Failure(id 0, HandlerFailure")
        );
        Assert.DoesNotContain("Cancel(id 0)", peers.Caller.Frames);
        Assert.True(result.IsFaulted);
        var end = await Assert.ThrowsAsync<ChannelException>(() => result);
        Assert.Equal(ChannelExceptionKind.ChannelEnd, end.Kind);
    }

    [Theory]
    [InlineData("Add", true, false)]
    [InlineData("Sum.MessageItem", true, false)]
    [InlineData("Add.ResponseEnd", false, false)]
    [InlineData("Divide.Failure", false, false)]
    [InlineData("Count.ResponseStart", false, true)]
    [InlineData("Count.ResponseItem", false, true)]
    public async Task should_settle_the_exchange_when_another_channel_fails_during_decode(
        string payload,
        bool isRejected,
        bool isCancelled
    )
    {
        var other = CreatePeers();
        CloseOnDecode(payload, other.UserChannel);
        var result = Start(payload);

        Assert.Same(error, Assert.Throws<InvalidOperationException>(() => hub.RunReadyWork()));
        hub.RunReadyWork();

        Assert.True(result.IsFaulted);
        var failure = await Assert.ThrowsAsync<ChannelException>(() => result);
        Assert.Equal(ErrorCode.HandlerFailure, failure.Code);
        Assert.Equal(
            isRejected ? 1 : 0,
            peers.Receiver.Frames.Count(frame => frame == "Failure(id 0, HandlerFailure, )")
        );
        Assert.Equal(
            isCancelled ? 1 : 0,
            peers.Caller.Frames.Count(frame => frame == "Cancel(id 0)")
        );
        Assert.Null(peers.UserChannel.CloseReason);
        Assert.Null(peers.Calculator.CloseReason);
        var next = peers.UserChannel.AddAsync(new Add(1, 2), Token);
        hub.RunReadyWork();
        Assert.True(next.IsCompletedSuccessfully);
        Assert.Equal(3, await next);
    }
}
