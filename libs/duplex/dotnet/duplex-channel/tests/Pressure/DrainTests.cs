namespace Typeport.Duplex.Tests.Pressure;

public class DrainTests
{
    [Fact]
    public async Task should_write_a_deferred_rejection_before_a_blocked_item()
    {
        using var fixture = new DrainSetup();
        fixture.Driver.QueuedBytes = DrainSetup.Full;
        var write = fixture.sum.Writer.WriteAsync(7).AsTask();
        fixture.RejectUnknown();
        Assert.False(write.IsCompleted);
        Assert.Empty(fixture.Driver.Frames);
        fixture.Resume();
        Assert.Collection(
            fixture.Driver.Frames,
            frame => Assert.StartsWith("Failure(id 42,", frame),
            frame => Assert.StartsWith("MessageItem(id 0,", frame)
        );
        Assert.True(write.IsCompletedSuccessfully);
        await write;
        Assert.False(fixture.Driver.Transport.Writer.IsWaitingForCapacity);
    }

    [Fact]
    public async Task should_recheck_rejections_after_a_capacity_callback_for_a_write()
    {
        using var fixture = new DrainSetup();
        fixture.Driver.OnCapacity = () =>
        {
            fixture.Driver.QueuedBytes = DrainSetup.Full;
            fixture.RejectUnknown();
            fixture.Driver.QueuedBytes = 0;
        };
        var write = fixture.sum.Writer.WriteAsync(7).AsTask();
        Assert.False(write.IsCompleted);
        Assert.True(fixture.Driver.Transport.Writer.IsWaitingForCapacity);
        fixture.Resume();
        Assert.Collection(
            fixture.Driver.Frames,
            frame => Assert.StartsWith("Failure(id 42,", frame),
            frame => Assert.StartsWith("MessageItem(id 0,", frame)
        );
        Assert.True(write.IsCompletedSuccessfully);
        await write;
    }

    [Fact]
    public async Task should_stop_a_write_when_its_capacity_callback_closes_the_channel()
    {
        using var fixture = new DrainSetup();
        fixture.Driver.OnCapacity = () => fixture.peers.UserChannel.Close();
        var write = fixture.sum.Writer.WriteAsync(7).AsTask();
        fixture.Resume();
        Assert.True(write.IsFaulted);
        var error = await Assert.ThrowsAsync<ChannelException>(() => write);
        Assert.Equal(ErrorCode.ClosedChannel, error.Code);
        Assert.DoesNotContain(
            fixture.Driver.Frames,
            frame => frame.StartsWith("MessageItem(", StringComparison.Ordinal)
        );
        Assert.False(fixture.Driver.Transport.Writer.IsWaitingForCapacity);
    }
}
