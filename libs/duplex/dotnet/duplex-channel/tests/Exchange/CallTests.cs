using Typeport.Duplex.TestSupport.Calculator.Client;
using static Typeport.Duplex.Tests.Exchange.RequestSetup;

namespace Typeport.Duplex.Tests.Exchange;

using Provider = Typeport.Duplex.TestSupport.Calculator.Provider;

public class CallTests
{
    [Fact]
    public async Task should_reserve_independent_ids_and_keep_the_preconnection_order()
    {
        var handlers = new Handlers();
        var peers = new Peers(new Hub(), handlers, new ChannelOptions { MaxQueue = 3 });
        var user = peers.UserChannel;
        using var cancel = new CancellationTokenSource();
        user.Send(new Log("before"));
        var withdrawn = user.AddAsync(new Add(20, 2), cancel.Token);
        var forward = user.AddAsync(new Add(2, 3), Token);
        var excess = user.AddAsync(new Add(9, 9), Token);
        cancel.Cancel();
        user.Send(new Log("after"));
        var reverse = peers.Calculator.ConfirmAsync(new Provider.Confirm("continue?"), Token);
        peers.Hub.RunReadyWork();
        Assert.Equal(["before", "add", "after"], handlers.Events);
        Assert.True(withdrawn.IsCanceled);
        Assert.DoesNotContain(peers.Caller.Frames, frame => frame.StartsWith("Cancel("));
        Assert.Equal(
            ErrorCode.Overload,
            (await Assert.ThrowsAsync<ChannelException>(() => excess)).Code
        );
        Assert.Equal(5, await forward);
        Assert.True(await reverse);
    }

    [Fact]
    public async Task should_separate_declared_failure_from_rejection_and_preserve_earlier_replies()
    {
        var peers = new Peers(new Hub(), new Handlers());
        peers.Connect();
        var forward = peers.UserChannel.AddAsync(new Add(2, 3), Token);
        var reverse = peers.Calculator.ConfirmAsync(new Provider.Confirm("continue?"), Token);
        var divide = peers.UserChannel.DivideAsync(new Divide(1, 0), Token);
        peers.Hub.RunReadyWork();
        Assert.Contains(peers.Caller.Frames, frame => frame.StartsWith("Message(type 1, id 0,"));
        Assert.Contains(peers.Receiver.Frames, frame => frame.StartsWith("Message(type 0, id 0,"));
        Assert.Equal(5, await forward);
        Assert.True(await reverse);
        Assert.Equal(DivisionFailure.ByZero, (await divide).Failure);
    }

    [Fact]
    public async Task should_rotate_credit_and_complete_both_stream_directions_after_await()
    {
        var hub = new Hub();
        var peers = new Peers(hub, new Handlers(), new ChannelOptions { StreamWindow = 2 });
        peers.Connect();
        using var sum = peers.UserChannel.Sum(new Sum(), Token);
        using var count = peers.UserChannel.Count(new Count(5), Token);
        var produce = Task.Run(
            async () =>
            {
                for (var i = 1; i <= 5; i++)
                    await sum.Writer.WriteAsync(i).ConfigureAwait(false);
                await sum.Writer.FinishAsync().ConfigureAwait(false);
            },
            TestContext.Current.CancellationToken
        );
        var consume = Task.Run(
            async () =>
            {
                var items = new List<uint>();
                while (await count.ReadAsync().ConfigureAwait(false) is { HasValue: true } item)
                    items.Add(item.Value);
                return items;
            },
            TestContext.Current.CancellationToken
        );
        peers.PumpUntil(() => consume.IsCompleted && produce.IsCompleted && sum.Result.IsCompleted);
        await produce;
        Assert.Equal([1u, 2u, 3u, 4u, 5u], await consume);
        Assert.Equal(Phase.Active, await count.Start);
        Assert.Equal(15uL, await count.Result);
        Assert.Equal(15, await sum.Result);
    }

    [Fact]
    public async Task should_exclude_time_blocked_on_response_credit()
    {
        long now = 0;
        var peers = new Peers(
            new Hub(() => now),
            new Handlers(),
            new ChannelOptions { StreamWindow = 1 }
        );
        peers.Connect();
        using var count = peers.UserChannel.Count(new Count(2), Token);
        peers.Hub.RunReadyWork();
        now = 5000;
        peers.Hub.RunReadyWork();
        Assert.False(count.Result.IsCompleted);
        Assert.Equal(1u, (await count.ReadAsync()).Value);
        peers.PumpUntil(() => count.Result.IsCompleted);
        Assert.Equal(2u, (await count.ReadAsync()).Value);
        Assert.False((await count.ReadAsync()).HasValue);
        Assert.Equal(3uL, await count.Result);
    }
}
