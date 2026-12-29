using static Typeport.Duplex.Tests.Exchange.RequestSetup;

namespace Typeport.Duplex.Tests.Exchange;

/// <summary>A peer that sends a third item to requests with a window of two.</summary>
public class OverrunTests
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
        var fixture = new OverrunSetup();
        var reader = fixture.StartSum();
        var first = readFirst ? reader.ReadAsync().AsTask() : null;
        var mark = behindFragment ? fixture.Transport.Order.Reserve() : null;

        fixture.Send(frames => fixture.WriteItems(frames, 10, 20, 30));
        fixture.Send(frames => fixture.WriteItems(frames, 40));
        fixture.Send(frames => frames.WriteCancel(0));

        Assert.Equal([OverrunSetup.Rejection], fixture.Frames);
        Assert.True(fixture.router.Cancellations[0].IsCancellationRequested);
        if (mark != null)
        {
            Assert.False(first?.IsCompleted ?? false);
            Assert.False(reader.Result.IsCompleted);
            fixture.Transport.Order.Release(mark);
            fixture.hub.RunReadyWork();
        }
        Assert.Equal(10, (await (first ?? reader.ReadAsync().AsTask())).Value);
        Assert.Equal(20, (await reader.ReadAsync()).Value);
        await AssertOverload(reader.ReadAsync().AsTask());
        await AssertOverload(reader.Result);
        fixture.router.Response.SetResult(30);
        fixture.hub.RunReadyWork();
        Assert.Equal([OverrunSetup.Rejection], fixture.Frames);
    }

    [Theory]
    [InlineData(false)]
    [InlineData(true)]
    public void should_not_start_a_request_that_overruns_before_its_dispatch(bool behindFragment)
    {
        var fixture = new OverrunSetup();
        var mark = behindFragment ? fixture.Transport.Order.Reserve() : null;

        fixture.Send(frames =>
        {
            OverrunSetup.WriteSum(frames);
            fixture.WriteItems(frames, 10, 20, 30);
        });
        Assert.Equal([OverrunSetup.Rejection], fixture.Frames);
        if (mark != null)
            fixture.Transport.Order.Release(mark);
        fixture.hub.RunReadyWork();

        Assert.Empty(fixture.router.Readers);
        Assert.Equal([OverrunSetup.Rejection], fixture.Frames);
        fixture.Send(OverrunSetup.WriteSum);
        Assert.Single(fixture.router.Readers);
        Assert.Equal([OverrunSetup.Rejection, OverrunSetup.Credit], fixture.Frames);
    }

    [Fact]
    public async Task should_keep_accepted_items_apart_from_a_request_that_reuses_the_id()
    {
        var fixture = new OverrunSetup();
        var reader = fixture.StartSum();
        var mark = fixture.Transport.Order.Reserve();
        fixture.Send(frames => fixture.WriteItems(frames, 10, 20, 30));
        fixture.Send(frames =>
        {
            OverrunSetup.WriteSum(frames);
            fixture.WriteItems(frames, 50);
        });
        fixture.Transport.Order.Release(mark);
        fixture.hub.RunReadyWork();

        Assert.Equal(10, (await reader.ReadAsync()).Value);
        Assert.Equal(20, (await reader.ReadAsync()).Value);
        await AssertOverload(reader.ReadAsync().AsTask());
        Assert.Equal(2, fixture.router.Readers.Count);
        Assert.Equal(50, (await fixture.router.Readers[1].ReadAsync()).Value);
        Assert.False(fixture.router.Cancellations[1].IsCancellationRequested);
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
        var fixture = new OverrunSetup();
        var reader = fixture.StartSum();
        var read = reader.ReadAsync().AsTask();
        var mark = fixture.Transport.Order.Reserve();
        fixture.Send(frames => fixture.WriteItems(frames, 10, 20, 30));
        Assert.False(read.IsCompleted);

        switch (end)
        {
            case "close":
                fixture.peers.Calculator.Close();
                break;
            case "peer close":
                fixture.Send(CloseSetup.WriteClose);
                break;
            case "disconnect":
                fixture.Transport.Disconnect();
                break;
            default:
                fixture.hub.Stop();
                break;
        }
        fixture.hub.RunReadyWork();

        Assert.True(read.IsFaulted);
        await AssertOverload(read);
        await AssertOverload(reader.Result);
        fixture.Transport.Order.Release(mark);
        fixture.hub.RunReadyWork();
        Assert.Equal(1, fixture.Frames.Count(frame => frame == OverrunSetup.Rejection));
    }

    [Fact]
    public async Task should_deliver_accepted_items_while_the_rejection_waits_for_capacity()
    {
        var fixture = new OverrunSetup();
        var reader = fixture.StartSum();
        fixture.peers.Receiver.QueuedBytes = 1 << 24;
        fixture.Send(frames => fixture.WriteItems(frames, 10, 20, 30));

        Assert.True(fixture.router.Cancellations[0].IsCancellationRequested);
        Assert.Equal(10, (await reader.ReadAsync()).Value);
        Assert.Equal(20, (await reader.ReadAsync()).Value);
        await AssertOverload(reader.ReadAsync().AsTask());
        Assert.Empty(fixture.Frames);
        fixture.peers.Receiver.QueuedBytes = 0;
        fixture.Transport.ResumeWrites();
        fixture.hub.RunReadyWork();
        Assert.Equal([OverrunSetup.Rejection], fixture.Frames);
    }

    [Fact]
    public async Task should_end_at_an_accepted_item_that_the_codec_cannot_decode()
    {
        var fixture = new OverrunSetup();
        var reader = fixture.StartSum();
        var mark = fixture.Transport.Order.Reserve();
        fixture.Send(frames => fixture.WriteItems(frames, 10, 20, 30));
        var decoded = 0;
        fixture.codec.OnDecode = _ =>
        {
            if (++decoded == 2)
                throw new InvalidOperationException("malformed item");
        };
        fixture.Transport.Order.Release(mark);
        fixture.hub.RunReadyWork();

        Assert.Equal(10, (await reader.ReadAsync()).Value);
        await AssertOverload(reader.ReadAsync().AsTask());
        Assert.Equal([OverrunSetup.Rejection], fixture.Frames);
    }
}
