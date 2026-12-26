using Typeport.Duplex.Strategy;
using Typeport.Duplex.TestSupport;
using static Typeport.Duplex.Tests.ProviderSetup;

namespace Typeport.Duplex.Tests;

public class DrainTests : DrainSetup
{
    [Theory]
    [InlineData(false, true, false)]
    [InlineData(false, false, true)]
    [InlineData(true, true, true)]
    [InlineData(true, false, false)]
    public void should_stop_draining_after_session_end(bool retry, bool last, bool reuse)
    {
        channel.Send(CreateLargeProgress());
        channel.Send(CreateLargeProgress());
        if (!last)
            channel.Send(FixtureSetup.CreateProgress(new("stale")));
        if (retry)
            SetWriteLimitAfterAck(driver);
        driver.OnSend = () =>
        {
            if (retry)
                driver.OnSend = () => transport.Receive(EncodeClose());
            else
                transport.Receive(EncodeClose());
        };
        transport.Receive(FixtureSetup.CreateOpenBatch());
        hub.RunReadyWork();
        if (retry)
        {
            Assert.Equal(["Ack"], driver.ReadFrames());
            driver.QueuedBytes = 0;
            now = 10;
            hub.RunReadyWork();
        }
        Assert.Equal(retry ? ["ack", "end"] : new[] { "end" }, events);
        Assert.Null(channel.Connection);
        var frames = driver.ReadFrames();
        Assert.Equal(2, frames.Count(frame => frame.StartsWith("Message(")));
        Assert.DoesNotContain(Describe(next), frames);
        if (!reuse)
            driver.RandomBytes[0] = 1;
        transport.Receive(FixtureSetup.CreateOpenBatch());
        hub.RunReadyWork();
        Assert.Equal(reuse, channel.Connection == 1);
        Assert.Equal(["Ack", Describe(next)], driver.ReadFrames());
        now += 10;
        Assert.False(hub.RunReadyWork());
    }

    [Fact]
    public void should_not_repeat_a_notification_committed_during_a_capacity_check()
    {
        var first = FixtureSetup.CreateProgress(new("first"));
        channel.Send(first);
        SetWriteLimitAfterAck(driver);
        transport.Receive(FixtureSetup.CreateOpenBatch());
        hub.RunReadyWork();
        Assert.Equal(["Ack"], driver.ReadFrames());
        driver.QueuedBytes = 0;
        driver.OnCapacity = () => channel.Send(next);
        now = 10;
        hub.RunReadyWork();
        Assert.Equal([Describe(first), Describe(next)], driver.ReadFrames());
        now = 20;
        Assert.False(hub.RunReadyWork());
    }

    [Fact]
    public void should_send_from_a_handler_after_the_original_notifications_during_retry()
    {
        var large = CreateLargeProgress();
        for (var index = 0; index < 3; index++)
            channel.Send(large);
        SetWriteLimitAfterAck(driver);
        transport.Receive(FixtureSetup.CreateOpenBatch());
        hub.RunReadyWork();
        Assert.Equal(["Ack"], driver.ReadFrames());
        router.OnLog = () => channel.Send(next);
        driver.OnSend = () => transport.Receive(EncodeLog());
        driver.QueuedBytes = 0;
        now = 10;
        hub.RunReadyWork();
        Assert.Equal(
            [Describe(large), Describe(large), Describe(large), Describe(next)],
            driver.ReadFrames()
        );
        now = 20;
        Assert.False(hub.RunReadyWork());
    }

    [Theory]
    [InlineData(true)]
    [InlineData(false)]
    public void should_preserve_rejection_order_during_capacity_checks(bool block)
    {
        transport.Receive(FixtureSetup.CreateOpenBatch());
        hub.RunReadyWork();
        driver.ReadFrames();
        driver.OnCapacity = () =>
        {
            transport.Receive(EncodeRequest(2));
            if (block)
                driver.QueuedBytes = DeliveryLimits.MaxBufferedBytes;
        };
        transport.Receive(EncodeRequest(1));
        hub.RunReadyWork();
        if (block)
        {
            Assert.Empty(driver.SentBatches);
            driver.QueuedBytes = 0;
            now = 10;
            hub.RunReadyWork();
        }
        Assert.Collection(
            driver.ReadFrames(),
            frame => Assert.StartsWith("Failure(id 1,", frame),
            frame => Assert.StartsWith("Failure(id 2,", frame)
        );
        now += 10;
        Assert.False(hub.RunReadyWork());
    }

    [Theory]
    [InlineData(false)]
    [InlineData(true)]
    public void should_send_from_a_handler_during_rejection(bool duringFlush)
    {
        transport.Receive(FixtureSetup.CreateOpenBatch());
        hub.RunReadyWork();
        driver.ReadFrames();
        router.OnLog = () => channel.Send(next);
        if (duringFlush)
        {
            driver.QueuedBytes = DeliveryLimits.MaxBufferedBytes;
            for (var id = 1u; id <= 15000; id++)
                transport.Receive(EncodeRequest(id));
            driver.OnSend = () => transport.Receive(EncodeLog());
            driver.QueuedBytes = 0;
            now = 10;
        }
        else
        {
            driver.OnCapacity = () => transport.Receive(EncodeLog());
            transport.Receive(EncodeRequest(1));
        }
        hub.RunReadyWork();
        var frames = driver.ReadFrames();
        Assert.Equal(duringFlush ? 15001 : 2, frames.Count);
        Assert.StartsWith("Failure(id 1,", frames[0]);
        Assert.Equal(Describe(next), frames[^1]);
    }

    [Fact]
    public void should_fail_direct_send_if_its_drain_closes_the_session()
    {
        channel.Send(CreateLargeProgress());
        channel.Send(CreateLargeProgress());
        SetWriteLimitAfterAck(driver);
        transport.Receive(FixtureSetup.CreateOpenBatch());
        hub.RunReadyWork();
        Assert.Equal(["Ack"], driver.ReadFrames());
        driver.QueuedBytes = 0;
        driver.OnSend = () =>
        {
            transport.Receive(EncodeClose());
            transport.Receive(FixtureSetup.CreateOpenBatch());
        };
        var error = Assert.Throws<ChannelException>(() =>
            channel.SendPrompt(FixtureSetup.CreateProgress(new("old")))
        );
        Assert.Equal(ChannelExceptionKind.ChannelEnd, error.Kind);
        Assert.Equal(ErrorCode.Denial, error.Code);
        hub.RunReadyWork();
        Assert.Equal(["ack", "end", "ack"], events);
        var frames = driver.ReadFrames();
        Assert.Equal(4, frames.Count);
        Assert.Equal(["Ack", Describe(next)], frames.Skip(2));
    }

    [Fact]
    public void should_not_let_an_old_retry_dequeue_or_cancel_replacement_work()
    {
        transport.Receive(FixtureSetup.CreateOpenBatch());
        hub.RunReadyWork();
        driver.ReadFrames();
        driver.QueuedBytes = DeliveryLimits.MaxBufferedBytes;
        var request = EncodeRequest(7);
        transport.Receive(request);
        driver.OnCapacity = () =>
        {
            transport.Receive(EncodeClose());
            transport.Receive(FixtureSetup.CreateOpenBatch());
        };
        now = 10;
        hub.RunReadyWork();
        Assert.Null(channel.Connection);
        Assert.Empty(driver.SentBatches);
        driver.QueuedBytes = 0;
        now = 20;
        hub.RunReadyWork();
        Assert.Equal(["Ack", Describe(next)], driver.ReadFrames());
        transport.Receive(request);
        hub.RunReadyWork();
        Assert.StartsWith("Failure(id 7,", Assert.Single(driver.ReadFrames()));
    }
}
