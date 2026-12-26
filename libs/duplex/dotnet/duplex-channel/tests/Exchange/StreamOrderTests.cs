using Typeport.Duplex.TestSupport.Calculator.Client;
using static Typeport.Duplex.Tests.Exchange.StreamOrderSetup;

namespace Typeport.Duplex.Tests.Exchange;

public class StreamOrderTests
{
    [Theory]
    [InlineData(false, false)]
    [InlineData(false, true)]
    [InlineData(true, false)]
    [InlineData(true, true)]
    public async Task should_deliver_items_before_the_peer_error(bool close, bool readFirst)
    {
        var peers = Connect();
        using var count = peers.UserChannel.Count(
            new Count(2),
            TestContext.Current.CancellationToken
        );
        peers.Hub.RunReadyWork();
        peers.Caller.Frames.Clear();
        var first = readFirst ? count.ReadAsync().AsTask() : null;
        var reason = close ? ErrorCode.ClosedChannel : ErrorCode.Overload;
        ReceiveItems(peers, reason);

        Assert.True(count.Result.IsFaulted);
        Assert.Equal(Phase.Active, await count.Start);
        Assert.Equal(7u, (await (first ?? count.ReadAsync().AsTask())).Value);
        Assert.Equal(8u, (await count.ReadAsync()).Value);
        var end = count.ReadAsync().AsTask();
        Assert.True(end.IsFaulted);
        peers.Hub.RunReadyWork();
        Assert.Empty(peers.Caller.Frames);
        var error = await Assert.ThrowsAsync<ChannelException>(() => count.Result);
        Assert.Equal(reason, error.Code);
        Assert.Same(error, await Assert.ThrowsAsync<ChannelException>(() => end));
    }

    [Fact]
    public async Task should_discard_unread_items_on_local_cancellation()
    {
        var peers = Connect();
        using var cancellation = new CancellationTokenSource();
        using var count = peers.UserChannel.Count(new Count(2), cancellation.Token);
        peers.Hub.RunReadyWork();
        ReceiveItems(peers, null);
        Assert.Equal(Phase.Active, await count.Start);
        cancellation.Cancel();
        Assert.True(count.Result.IsCanceled);
        Assert.True(count.ReadAsync().IsCanceled);
    }
}
