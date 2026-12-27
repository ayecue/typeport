using Typeport.Duplex.Internal.Channel;
using Typeport.Duplex.TestSupport.Calculator.Client;
using static Typeport.Duplex.Tests.Exchange.RequestSetup;

namespace Typeport.Duplex.Tests.Exchange;

public class WriteQueueTests
{
    [Fact]
    public void should_reject_duplicate_writes_and_reuse_waiting_nodes()
    {
        var peers = new Peers(new Hub(), new Handlers());
        peers.Connect();
        using var first = peers.UserChannel.Sum(new Sum(), Token);
        using var second = peers.UserChannel.Sum(new Sum(), Token);
        peers.Hub.RunReadyWork();
        var driver = peers.Caller;
        driver.Frames.Clear();
        driver.QueuedBytes = 1 << 24;
        var head = Assert.IsAssignableFrom<WriteWork>(first.Writer);
        var waiting = Assert.IsAssignableFrom<WriteWork>(second.Writer);
        var one = first.Writer.WriteAsync(1).AsTask();
        var two = second.Writer.WriteAsync(2).AsTask();
        Assert.Null(head.QueueNode);
        var node = waiting.QueueNode;
        Assert.NotNull(node);
        Assert.Throws<InvalidOperationException>(head.Submit);
        Assert.Throws<InvalidOperationException>(waiting.Submit);
        var other = new WriteQueue(head.Entry.Store);
        Assert.Throws<InvalidOperationException>(() => other.Add(head));
        Assert.Throws<InvalidOperationException>(() => other.Add(waiting));
        Assert.False(other.HasPending);
        driver.QueuedBytes = 0;
        driver.Transport.ResumeWrites();
        peers.Hub.RunReadyWork();
        Assert.True(one.IsCompletedSuccessfully);
        Assert.True(two.IsCompletedSuccessfully);
        Assert.Null(node.List);

        driver.QueuedBytes = 1 << 24;
        var endOne = first.Writer.FinishAsync().AsTask();
        var endTwo = second.Writer.FinishAsync().AsTask();
        Assert.Null(head.QueueNode);
        Assert.Same(node, waiting.QueueNode);
        driver.QueuedBytes = 0;
        driver.Transport.ResumeWrites();
        peers.Hub.RunReadyWork();
        Assert.True(endOne.IsCompletedSuccessfully);
        Assert.True(endTwo.IsCompletedSuccessfully);
        Assert.False(head.Entry.Store.Writes.HasPending);
        Assert.Collection(
            driver.Frames,
            frame => Assert.StartsWith("MessageItem(id 0,", frame),
            frame => Assert.StartsWith("MessageItem(id 1,", frame),
            frame => Assert.StartsWith("MessageEnd(id 0,", frame),
            frame => Assert.StartsWith("MessageEnd(id 1,", frame)
        );
    }

    [Fact]
    public void should_preserve_fifo_after_repeated_head_middle_and_tail_withdrawals()
    {
        var peers = new Peers(new Hub(), new Handlers());
        peers.Connect();
        using var first = peers.UserChannel.Sum(new Sum(), Token);
        using var second = peers.UserChannel.Sum(new Sum(), Token);
        using var middle = peers.UserChannel.Sum(new Sum(), Token);
        using var fourth = peers.UserChannel.Sum(new Sum(), Token);
        using var last = peers.UserChannel.Sum(new Sum(), Token);
        peers.Hub.RunReadyWork();
        var driver = peers.Caller;
        driver.Frames.Clear();
        driver.QueuedBytes = 1 << 24;
        var writes = new[] { first, second, middle, fourth, last }
            .Select(call => call.Writer.WriteAsync(1).AsTask())
            .ToArray();
        Assert.All(writes, write => Assert.False(write.IsCompleted));
        foreach (var call in new[] { middle, last, first })
        {
            call.Dispose();
            Assert.IsAssignableFrom<WriteWork>(call.Writer).Withdraw();
        }
        var promoted = Assert.IsAssignableFrom<WriteWork>(second.Writer);
        Assert.Throws<InvalidOperationException>(promoted.Submit);
        driver.QueuedBytes = 0;
        driver.Transport.ResumeWrites();
        peers.Hub.RunReadyWork();
        Assert.True(writes[0].IsCanceled);
        Assert.True(writes[1].IsCompletedSuccessfully);
        Assert.True(writes[2].IsCanceled);
        Assert.True(writes[3].IsCompletedSuccessfully);
        Assert.True(writes[4].IsCanceled);
        Assert.False(promoted.Entry.Store.Writes.HasPending);
        Assert.Collection(
            driver.Frames,
            frame => Assert.Equal("Cancel(id 2)", frame),
            frame => Assert.Equal("Cancel(id 4)", frame),
            frame => Assert.Equal("Cancel(id 0)", frame),
            frame => Assert.StartsWith("MessageItem(id 1,", frame),
            frame => Assert.StartsWith("MessageItem(id 3,", frame)
        );
    }

    [Theory]
    [InlineData(true)]
    [InlineData(false)]
    public void should_append_behind_the_promoted_writer_during_reentry(bool duringCapacityCheck)
    {
        var codec = new CallbackCodec();
        var peers = new Peers(new Hub(), new Handlers(), new ChannelOptions { Codec = codec });
        peers.Connect();
        using var first = peers.UserChannel.Sum(new Sum(), Token);
        using var second = peers.UserChannel.Sum(new Sum(), Token);
        using var third = peers.UserChannel.Sum(new Sum(), Token);
        peers.Hub.RunReadyWork();
        var driver = peers.Caller;
        driver.Frames.Clear();
        driver.QueuedBytes = 1 << 24;
        var one = first.Writer.WriteAsync(1).AsTask();
        var two = second.Writer.WriteAsync(2).AsTask();
        Task? three = null;
        var encoded = 0;
        void ReplaceHead()
        {
            first.Dispose();
            three = third.Writer.WriteAsync(3).AsTask();
        }
        if (duringCapacityCheck)
            driver.OnCapacity = ReplaceHead;
        codec.OnEncode = () =>
        {
            encoded++;
            if (!duringCapacityCheck && encoded == 1)
                ReplaceHead();
        };
        driver.QueuedBytes = 0;
        driver.Transport.ResumeWrites();
        // Cancellation inside the codec needs another turn to write the control frame.
        driver.Transport.ResumeWrites();
        peers.Hub.RunReadyWork();
        Assert.True(one.IsCanceled);
        Assert.True(two.IsCompletedSuccessfully);
        Assert.True(three?.IsCompletedSuccessfully);
        Assert.Equal(duringCapacityCheck ? 2 : 3, encoded);
        Assert.Collection(
            driver.Frames,
            frame => Assert.Equal("Cancel(id 0)", frame),
            frame => Assert.StartsWith("MessageItem(id 1,", frame),
            frame => Assert.StartsWith("MessageItem(id 2,", frame)
        );
    }
}
