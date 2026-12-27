using Typeport.Duplex.Strategy;
using Typeport.Duplex.TestSupport;
using Typeport.Duplex.TestSupport.Tracking.Provider;

namespace Typeport.Duplex.Tests;

public class DeliveryScheduleTests
{
    [Fact]
    public void should_keep_the_previous_snapshot_if_final_admission_fails()
    {
        var fixture = new BindingSetup();
        var first = new Status("one", 1);
        fixture.channel.SubmitDelivery(first);
        var before = fixture.strategy.GetStats();
        var deadline = fixture.strategy.Deadline;
        fixture.now = 10;
        fixture.driver.OnCapacity = () =>
            fixture.driver.OnCapacity = () =>
                fixture.driver.QueuedBytes = DeliveryLimits.MaxBufferedBytes;

        var error = Assert.Throws<ChannelException>(() =>
            fixture.channel.SubmitDelivery(new Status("larger", 1))
        );
        Assert.Equal(ErrorCode.Overload, error.Code);
        Assert.Equal(before.PendingBytes, fixture.strategy.GetStats().PendingBytes);
        Assert.Equal(deadline, fixture.strategy.Deadline);
        Assert.False(fixture.strategy.IsReady);
        Assert.Equal(before.Replaced, fixture.strategy.GetStats().Replaced);
        Assert.Equal(before.PendingBytes, fixture.transport.Writer.StrategyBytes);
        fixture.driver.QueuedBytes = 0;
        fixture.channel.FlushDelivery();
        fixture.hub.RunReadyWork();
        Assert.Contains(
            FixtureSetup.EncodeToHex(w => StatusCodec.Write(w, first)),
            Assert.Single(fixture.driver.ReadFrames())
        );
        Assert.Equal(0, fixture.transport.Writer.StrategyBytes);
    }

    [Fact]
    public void should_allow_a_new_submission_after_final_admission_refuses_the_first()
    {
        var fixture = new BindingSetup();
        var first = fixture.transport.RegisterStrategy(new FirstValue());
        fixture.channel.BindDelivery<FirstValue, int>(Location.MessageType, 80);
        var value = new Location(0, 0, 42);
        fixture.driver.OnCapacity = () =>
            fixture.driver.OnCapacity = () =>
                fixture.driver.QueuedBytes = DeliveryLimits.MaxBufferedBytes;

        var error = Assert.Throws<ChannelException>(() => fixture.channel.SubmitDelivery(value));
        Assert.Equal(ErrorCode.Overload, error.Code);
        Assert.Equal(0, fixture.transport.Writer.StrategyBytes);
        Assert.False(first.IsReady);
        fixture.driver.QueuedBytes = 0;
        Assert.Equal(DeliveryStatus.Stored, fixture.channel.SubmitDelivery(value));
        fixture.hub.RunReadyWork();
        Assert.Single(fixture.driver.ReadFrames());
        Assert.Equal(1, first.Committed);
    }

    [Fact]
    public void should_reserve_growth_for_a_waiting_endpoint_but_allow_a_same_size_replacement()
    {
        var fixture = new BindingSetup();
        ProviderSetup.CreateChannel(fixture.transport, []);
        fixture.hub.RunReadyWork();
        fixture.driver.ReadFrames();
        fixture.channel.SubmitDelivery(new Status("old", 1));
        fixture.driver.QueuedBytes = DeliveryLimits.MaxBufferedBytes;
        fixture.transport.Receive(FixtureSetup.CreateOpenBatch());
        fixture.driver.QueuedBytes = 0;
        Assert.Equal(DeliveryStatus.Replaced, fixture.channel.SubmitDelivery(new Status("new", 1)));
        var error = Assert.Throws<ChannelException>(() =>
            fixture.channel.SubmitDelivery(new Status("larger", 1))
        );
        Assert.Equal(ErrorCode.Overload, error.Code);
        fixture.transport.ResumeWrites();
        fixture.hub.RunReadyWork();
        Assert.Equal(["Ack"], fixture.driver.ReadFrames());
        Assert.Equal(
            DeliveryStatus.Replaced,
            fixture.channel.SubmitDelivery(new Status("larger", 1))
        );
    }

    [Fact]
    public void should_rotate_ready_strategies_after_a_stale_deadline()
    {
        var fixture = new BindingSetup();
        var stale = fixture.transport.RegisterStrategy(new OverdueStrategy());
        fixture.channel.BindDelivery<OverdueStrategy, int>(Location.MessageType, 80);
        var status = new Status("one", 1);
        fixture.channel.SubmitDelivery(status);
        fixture.channel.SubmitDelivery(new Location(0, 0, 2));
        fixture.driver.QueuedBytes = DeliveryLimits.MaxBufferedBytes;
        fixture.hub.RunReadyWork();
        fixture.now = 5;
        Assert.True(fixture.hub.RunReadyWork());
        Assert.Equal(1, stale.Advances);
        Assert.Empty(fixture.driver.SentBatches);
        fixture.channel.FlushDelivery();
        fixture.driver.QueuedBytes = 0;
        fixture.transport.ResumeWrites();
        fixture.hub.RunReadyWork();
        var frames = fixture.driver.ReadFrames();
        Assert.Equal(2, frames.Count);
        Assert.Contains(FixtureSetup.EncodeToHex(w => StatusCodec.Write(w, status)), frames[0]);
        Assert.Equal(1, stale.Committed);
        fixture.now = 100;
        Assert.False(fixture.hub.RunReadyWork());
    }

    [Fact]
    public void should_process_a_deadline_created_by_selection()
    {
        var fixture = new BindingSetup();
        var sequence = fixture.transport.RegisterStrategy(new Sequence());
        fixture.channel.BindDelivery<Sequence, int>(Location.MessageType, 80);
        fixture.channel.SubmitDelivery(new Location(0, 0, 1));
        fixture.channel.SubmitDelivery(new Location(0, 0, 2));
        fixture.hub.RunReadyWork();
        Assert.Equal(2, sequence.Committed);
        Assert.Equal(2, fixture.driver.ReadFrames().Count);
        Assert.False(fixture.hub.RunReadyWork());
    }

    [Fact]
    public void should_cancel_future_timers_after_disconnect_during_advance()
    {
        var fixture = new BindingSetup();
        var stale = fixture.transport.RegisterStrategy(
            new OverdueStrategy { OnAdvance = () => fixture.transport.Disconnect() }
        );
        fixture.channel.SubmitDelivery(new Status("one", 1));
        fixture.now = 5;
        Assert.True(fixture.hub.RunReadyWork());
        Assert.Equal(1, stale.Advances);
        Assert.Equal(0, fixture.strategy.GetStats().PendingBytes);
        fixture.now = 100;
        Assert.False(fixture.hub.RunReadyWork());
        Assert.Empty(fixture.driver.SentBatches);
    }

    [Fact]
    public void should_expire_before_submitting_at_the_deadline()
    {
        var fixture = new BindingSetup();
        var other = new Status("two", 2);
        var next = new Status("new", 1);
        fixture.channel.SubmitDelivery(new Status("old", 1));
        fixture.now = 20;
        fixture.channel.SubmitDelivery(other);
        var charge = fixture.strategy.GetStats().PendingBytes;
        fixture.driver.QueuedBytes = DeliveryLimits.MaxBufferedBytes;
        fixture.channel.FlushDelivery();
        fixture.hub.RunReadyWork();
        Assert.Empty(fixture.driver.SentBatches);
        fixture.now = 100;
        fixture.driver.QueuedBytes = DeliveryLimits.MaxBufferedBytes - charge;
        Assert.Equal(DeliveryStatus.Stored, fixture.channel.SubmitDelivery(next));
        Assert.Equal(1, fixture.strategy.GetStats().Expired);
        Assert.Equal(charge, fixture.strategy.GetStats().PendingBytes);
        fixture.driver.QueuedBytes = 0;
        fixture.channel.FlushDelivery();
        fixture.hub.RunReadyWork();
        Assert.Collection(
            fixture.driver.ReadFrames(),
            frame =>
                Assert.Contains(FixtureSetup.EncodeToHex(w => StatusCodec.Write(w, other)), frame),
            frame =>
                Assert.Contains(FixtureSetup.EncodeToHex(w => StatusCodec.Write(w, next)), frame)
        );
    }

    [Fact]
    public void should_preserve_future_deadlines_after_an_overdue_strategy()
    {
        var fixture = new BindingSetup();
        var stale = fixture.transport.RegisterStrategy(new OverdueStrategy());
        fixture.channel.SubmitDelivery(new Status("one", 1));
        fixture.now = 5;
        Assert.True(fixture.hub.RunReadyWork());
        Assert.Equal(1, stale.Advances);
        fixture.now = 99;
        Assert.False(fixture.hub.RunReadyWork());
        fixture.now = 100;
        Assert.True(fixture.hub.RunReadyWork());
        Assert.Equal(2, stale.Advances);
        Assert.Equal(1, fixture.strategy.GetStats().Expired);
        Assert.False(fixture.hub.RunReadyWork());
    }

    [Fact]
    public void should_reject_the_submission_if_advance_disconnects_the_transport()
    {
        var fixture = new BindingSetup();
        fixture.transport.RegisterStrategy(
            new OverdueStrategy { OnAdvance = () => fixture.transport.Disconnect() }
        );
        fixture.channel.SubmitDelivery(new Status("one", 1));
        fixture.now = 5;
        var failure = Assert.Throws<ChannelException>(() =>
            fixture.channel.SubmitDelivery(new Status("two", 1))
        );
        Assert.Equal(ChannelExceptionKind.Unavailable, failure.Kind);
        Assert.Equal(0, fixture.strategy.GetStats().PendingBytes);
        fixture.now = 100;
        Assert.False(fixture.hub.RunReadyWork());
    }

    [Theory]
    [InlineData(true)]
    [InlineData(false)]
    public void should_poll_until_the_driver_has_capacity(bool withWriter)
    {
        var fixture = new BindingSetup();
        if (withWriter)
        {
            ProviderSetup.CreateChannel(fixture.transport, []);
            fixture.hub.RunReadyWork();
            fixture.transport.Receive(FixtureSetup.CreateOpenBatch());
            fixture.hub.RunReadyWork();
            fixture.driver.ReadFrames();
        }
        fixture.channel.SubmitDelivery(new Status("one", 1));
        fixture.driver.QueuedBytes = DeliveryLimits.MaxBufferedBytes;
        if (withWriter)
            fixture.transport.Receive(ProviderSetup.EncodeRequest(7));
        fixture.channel.FlushDelivery();
        fixture.hub.RunReadyWork();
        fixture.now = 9;
        Assert.False(fixture.hub.RunReadyWork());
        fixture.now = 10;
        Assert.True(fixture.hub.RunReadyWork());
        Assert.Empty(fixture.driver.SentBatches);
        fixture.driver.QueuedBytes = 0;
        fixture.now = 19;
        Assert.False(fixture.hub.RunReadyWork());
        fixture.now = 20;
        Assert.True(fixture.hub.RunReadyWork());
        var frames = fixture.driver.ReadFrames();
        Assert.Single(frames, frame => frame.StartsWith("Message("));
        if (withWriter)
            Assert.Single(frames, frame => frame.StartsWith("Failure(id 7,"));
        fixture.now = 100;
        Assert.False(fixture.hub.RunReadyWork());
    }
}
