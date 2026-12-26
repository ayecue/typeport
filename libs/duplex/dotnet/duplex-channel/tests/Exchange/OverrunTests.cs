using static Typeport.Duplex.Tests.Exchange.RequestSetup;

namespace Typeport.Duplex.Tests.Exchange;

/// <summary>A peer that sends a third item to requests with a window of two.</summary>
public class OverrunTests : OverrunSetup
{
    [Theory]
    [InlineData(false, false)]
    [InlineData(false, true)]
    [InlineData(true, false)]
    [InlineData(true, true)]
    public async Task should_deliver_accepted_items_before_the_overload(
        bool behindFragment,
        bool readFirst
    )
    {
        var reader = StartSum();
        var first = readFirst ? reader.ReadAsync().AsTask() : null;
        var mark = behindFragment ? Transport.Order.Reserve() : null;

        Send(frames => WriteItems(frames, 10, 20, 30));
        Send(frames => WriteItems(frames, 40));
        Send(frames => frames.WriteCancel(0));

        Assert.Equal([Rejection], Frames);
        Assert.True(router.Cancellations[0].IsCancellationRequested);
        if (mark != null)
        {
            Assert.False(first?.IsCompleted ?? false);
            Assert.False(reader.Result.IsCompleted);
            Transport.Order.Release(mark);
            hub.RunReadyWork();
        }
        Assert.Equal(10, (await (first ?? reader.ReadAsync().AsTask())).Value);
        Assert.Equal(20, (await reader.ReadAsync()).Value);
        await AssertOverload(reader.ReadAsync().AsTask());
        await AssertOverload(reader.Result);
        router.Response.SetResult(30);
        hub.RunReadyWork();
        Assert.Equal([Rejection], Frames);
    }

    [Theory]
    [InlineData(false)]
    [InlineData(true)]
    public void should_not_start_a_request_that_overruns_before_its_dispatch(bool behindFragment)
    {
        var mark = behindFragment ? Transport.Order.Reserve() : null;

        Send(frames =>
        {
            WriteSum(frames);
            WriteItems(frames, 10, 20, 30);
        });
        Assert.Equal([Rejection], Frames);
        if (mark != null)
            Transport.Order.Release(mark);
        hub.RunReadyWork();

        Assert.Empty(router.Readers);
        Assert.Equal([Rejection], Frames);
        Send(WriteSum);
        Assert.Single(router.Readers);
        Assert.Equal([Rejection, Credit], Frames);
    }

    [Fact]
    public async Task should_keep_accepted_items_apart_from_a_request_that_reuses_the_id()
    {
        var reader = StartSum();
        var mark = Transport.Order.Reserve();
        Send(frames => WriteItems(frames, 10, 20, 30));
        Send(frames =>
        {
            WriteSum(frames);
            WriteItems(frames, 50);
        });
        Transport.Order.Release(mark);
        hub.RunReadyWork();

        Assert.Equal(10, (await reader.ReadAsync()).Value);
        Assert.Equal(20, (await reader.ReadAsync()).Value);
        await AssertOverload(reader.ReadAsync().AsTask());
        Assert.Equal(2, router.Readers.Count);
        Assert.Equal(50, (await router.Readers[1].ReadAsync()).Value);
        Assert.False(router.Cancellations[1].IsCancellationRequested);
    }

    [Theory]
    [InlineData("close")]
    [InlineData("peer close")]
    [InlineData("disconnect")]
    [InlineData("stop")]
    public async Task should_settle_a_read_when_the_channel_ends_before_the_accepted_items(
        string end
    )
    {
        var reader = StartSum();
        var read = reader.ReadAsync().AsTask();
        var mark = Transport.Order.Reserve();
        Send(frames => WriteItems(frames, 10, 20, 30));
        Assert.False(read.IsCompleted);

        switch (end)
        {
            case "close":
                peers.Calculator.Close();
                break;
            case "peer close":
                Send(CloseSetup.WriteClose);
                break;
            case "disconnect":
                Transport.Disconnect();
                break;
            default:
                hub.Stop();
                break;
        }
        hub.RunReadyWork();

        Assert.True(read.IsFaulted);
        await AssertOverload(read);
        await AssertOverload(reader.Result);
        Transport.Order.Release(mark);
        hub.RunReadyWork();
        Assert.Equal(1, Frames.Count(frame => frame == Rejection));
    }

    [Fact]
    public async Task should_deliver_accepted_items_while_the_rejection_waits_for_capacity()
    {
        var reader = StartSum();
        peers.Receiver.QueuedBytes = 1 << 24;
        Send(frames => WriteItems(frames, 10, 20, 30));

        Assert.True(router.Cancellations[0].IsCancellationRequested);
        Assert.Equal(10, (await reader.ReadAsync()).Value);
        Assert.Equal(20, (await reader.ReadAsync()).Value);
        await AssertOverload(reader.ReadAsync().AsTask());
        Assert.Empty(Frames);
        peers.Receiver.QueuedBytes = 0;
        Transport.ResumeWrites();
        hub.RunReadyWork();
        Assert.Equal([Rejection], Frames);
    }

    [Fact]
    public async Task should_end_at_an_accepted_item_that_the_codec_cannot_decode()
    {
        var reader = StartSum();
        var mark = Transport.Order.Reserve();
        Send(frames => WriteItems(frames, 10, 20, 30));
        var decoded = 0;
        codec.OnDecode = _ =>
        {
            if (++decoded == 2)
                throw new InvalidOperationException("malformed item");
        };
        Transport.Order.Release(mark);
        hub.RunReadyWork();

        Assert.Equal(10, (await reader.ReadAsync()).Value);
        await AssertOverload(reader.ReadAsync().AsTask());
        Assert.Equal([Rejection], Frames);
    }
}
