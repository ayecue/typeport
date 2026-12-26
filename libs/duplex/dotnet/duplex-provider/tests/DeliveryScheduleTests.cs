using Typeport.Duplex.Strategy;
using Typeport.Duplex.TestSupport;
using Typeport.Duplex.TestSupport.Tracking.Provider;

namespace Typeport.Duplex.Tests;

public class DeliveryScheduleTests : BindingSetup
{
    [Fact]
    public void should_keep_the_previous_snapshot_if_final_admission_fails()
    {
        var first = new Status("one", 1);
        channel.OfferDelivery(first);
        var before = strategy.GetStats();
        var deadline = strategy.Deadline;
        now = 10;
        driver.OnCapacity = () =>
            driver.OnCapacity = () => driver.QueuedBytes = DeliveryLimits.MaxBufferedBytes;

        var error = Assert.Throws<ChannelException>(() =>
            channel.OfferDelivery(new Status("larger", 1))
        );
        Assert.Equal(ErrorCode.Overload, error.Code);
        Assert.Equal(before.PendingBytes, strategy.GetStats().PendingBytes);
        Assert.Equal(deadline, strategy.Deadline);
        Assert.False(strategy.IsReady);
        Assert.Equal(before.Replaced, strategy.GetStats().Replaced);
        Assert.Equal(before.PendingBytes, transport.Writer.StrategyBytes);
        driver.QueuedBytes = 0;
        channel.FlushDelivery();
        hub.RunReadyWork();
        Assert.Contains(
            FixtureSetup.EncodeToHex(w => StatusCodec.Write(w, first)),
            Assert.Single(driver.ReadFrames())
        );
        Assert.Equal(0, transport.Writer.StrategyBytes);
    }

    [Fact]
    public void should_allow_a_new_offer_after_final_admission_refuses_the_first()
    {
        var first = transport.RegisterStrategy(new FirstValue());
        channel.BindDelivery<FirstValue, int>(Location.MessageType, 80);
        var value = new Location(0, 0, 42);
        driver.OnCapacity = () =>
            driver.OnCapacity = () => driver.QueuedBytes = DeliveryLimits.MaxBufferedBytes;

        var error = Assert.Throws<ChannelException>(() => channel.OfferDelivery(value));
        Assert.Equal(ErrorCode.Overload, error.Code);
        Assert.Equal(0, transport.Writer.StrategyBytes);
        Assert.False(first.IsReady);
        driver.QueuedBytes = 0;
        Assert.Equal(DeliveryStatus.Stored, channel.OfferDelivery(value));
        hub.RunReadyWork();
        Assert.Single(driver.ReadFrames());
        Assert.Equal(1, first.Committed);
    }

    [Fact]
    public void should_reserve_growth_for_a_waiting_endpoint_but_allow_a_same_size_replacement()
    {
        ProviderSetup.CreateChannel(transport, []);
        hub.RunReadyWork();
        driver.ReadFrames();
        channel.OfferDelivery(new Status("old", 1));
        driver.QueuedBytes = DeliveryLimits.MaxBufferedBytes;
        transport.Receive(FixtureSetup.CreateOpenBatch());
        driver.QueuedBytes = 0;
        Assert.Equal(DeliveryStatus.Replaced, channel.OfferDelivery(new Status("new", 1)));
        var error = Assert.Throws<ChannelException>(() =>
            channel.OfferDelivery(new Status("larger", 1))
        );
        Assert.Equal(ErrorCode.Overload, error.Code);
        transport.ResumeWrites();
        hub.RunReadyWork();
        Assert.Equal(["Ack"], driver.ReadFrames());
        Assert.Equal(DeliveryStatus.Replaced, channel.OfferDelivery(new Status("larger", 1)));
    }

    [Fact]
    public void should_rotate_ready_strategies_after_a_stale_deadline()
    {
        var stale = transport.RegisterStrategy(new OverdueStrategy());
        channel.BindDelivery<OverdueStrategy, int>(Location.MessageType, 80);
        var status = new Status("one", 1);
        channel.OfferDelivery(status);
        channel.OfferDelivery(new Location(0, 0, 2));
        driver.QueuedBytes = DeliveryLimits.MaxBufferedBytes;
        hub.RunReadyWork();
        now = 5;
        Assert.True(hub.RunReadyWork());
        Assert.Equal(1, stale.Advances);
        Assert.Empty(driver.SentBatches);
        channel.FlushDelivery();
        driver.QueuedBytes = 0;
        transport.ResumeWrites();
        hub.RunReadyWork();
        var frames = driver.ReadFrames();
        Assert.Equal(2, frames.Count);
        Assert.Contains(FixtureSetup.EncodeToHex(w => StatusCodec.Write(w, status)), frames[0]);
        Assert.Equal(1, stale.Committed);
        now = 100;
        Assert.False(hub.RunReadyWork());
    }

    [Fact]
    public void should_process_a_deadline_created_by_selection()
    {
        var sequence = transport.RegisterStrategy(new Sequence());
        channel.BindDelivery<Sequence, int>(Location.MessageType, 80);
        channel.OfferDelivery(new Location(0, 0, 1));
        channel.OfferDelivery(new Location(0, 0, 2));
        hub.RunReadyWork();
        Assert.Equal(2, sequence.Committed);
        Assert.Equal(2, driver.ReadFrames().Count);
        Assert.False(hub.RunReadyWork());
    }

    [Fact]
    public void should_cancel_future_timers_after_disconnect_during_advance()
    {
        var stale = transport.RegisterStrategy(
            new OverdueStrategy { OnAdvance = () => transport.Disconnect() }
        );
        channel.OfferDelivery(new Status("one", 1));
        now = 5;
        Assert.True(hub.RunReadyWork());
        Assert.Equal(1, stale.Advances);
        Assert.Equal(0, strategy.GetStats().PendingBytes);
        now = 100;
        Assert.False(hub.RunReadyWork());
        Assert.Empty(driver.SentBatches);
    }

    [Fact]
    public void should_expire_before_offering_at_the_deadline()
    {
        var other = new Status("two", 2);
        var next = new Status("new", 1);
        channel.OfferDelivery(new Status("old", 1));
        now = 20;
        channel.OfferDelivery(other);
        var charge = strategy.GetStats().PendingBytes;
        driver.QueuedBytes = DeliveryLimits.MaxBufferedBytes;
        channel.FlushDelivery();
        hub.RunReadyWork();
        Assert.Empty(driver.SentBatches);
        now = 100;
        driver.QueuedBytes = DeliveryLimits.MaxBufferedBytes - charge;
        Assert.Equal(DeliveryStatus.Stored, channel.OfferDelivery(next));
        Assert.Equal(1, strategy.GetStats().Expired);
        Assert.Equal(charge, strategy.GetStats().PendingBytes);
        driver.QueuedBytes = 0;
        channel.FlushDelivery();
        hub.RunReadyWork();
        Assert.Collection(
            driver.ReadFrames(),
            frame =>
                Assert.Contains(FixtureSetup.EncodeToHex(w => StatusCodec.Write(w, other)), frame),
            frame =>
                Assert.Contains(FixtureSetup.EncodeToHex(w => StatusCodec.Write(w, next)), frame)
        );
    }

    [Fact]
    public void should_preserve_future_deadlines_after_an_overdue_strategy()
    {
        var stale = transport.RegisterStrategy(new OverdueStrategy());
        channel.OfferDelivery(new Status("one", 1));
        now = 5;
        Assert.True(hub.RunReadyWork());
        Assert.Equal(1, stale.Advances);
        now = 99;
        Assert.False(hub.RunReadyWork());
        now = 100;
        Assert.True(hub.RunReadyWork());
        Assert.Equal(2, stale.Advances);
        Assert.Equal(1, strategy.GetStats().Expired);
        Assert.False(hub.RunReadyWork());
    }

    [Fact]
    public void should_reject_the_offer_if_advance_disconnects_the_transport()
    {
        transport.RegisterStrategy(
            new OverdueStrategy { OnAdvance = () => transport.Disconnect() }
        );
        channel.OfferDelivery(new Status("one", 1));
        now = 5;
        var failure = Assert.Throws<ChannelException>(() =>
            channel.OfferDelivery(new Status("two", 1))
        );
        Assert.Equal(ChannelExceptionKind.Unavailable, failure.Kind);
        Assert.Equal(0, strategy.GetStats().PendingBytes);
        now = 100;
        Assert.False(hub.RunReadyWork());
    }

    [Theory]
    [InlineData(true)]
    [InlineData(false)]
    public void should_poll_until_the_driver_has_capacity(bool withWriter)
    {
        if (withWriter)
        {
            ProviderSetup.CreateChannel(transport, []);
            hub.RunReadyWork();
            transport.Receive(FixtureSetup.CreateOpenBatch());
            hub.RunReadyWork();
            driver.ReadFrames();
        }
        channel.OfferDelivery(new Status("one", 1));
        driver.QueuedBytes = DeliveryLimits.MaxBufferedBytes;
        if (withWriter)
            transport.Receive(ProviderSetup.EncodeRequest(7));
        channel.FlushDelivery();
        hub.RunReadyWork();
        now = 9;
        Assert.False(hub.RunReadyWork());
        now = 10;
        Assert.True(hub.RunReadyWork());
        Assert.Empty(driver.SentBatches);
        driver.QueuedBytes = 0;
        now = 19;
        Assert.False(hub.RunReadyWork());
        now = 20;
        Assert.True(hub.RunReadyWork());
        var frames = driver.ReadFrames();
        Assert.Single(frames, frame => frame.StartsWith("Message("));
        if (withWriter)
            Assert.Single(frames, frame => frame.StartsWith("Failure(id 7,"));
        now = 100;
        Assert.False(hub.RunReadyWork());
    }
}
