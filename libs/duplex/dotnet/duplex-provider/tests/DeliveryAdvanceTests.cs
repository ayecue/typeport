using Typeport.Duplex.Internal.Frames;
using Typeport.Duplex.Internal.Network;
using Typeport.Duplex.Strategy;
using Typeport.Duplex.TestSupport;
using Typeport.Duplex.TestSupport.Tracking.Provider;

namespace Typeport.Duplex.Tests;

public class DeliveryAdvanceTests : AdvanceSetup
{
    [Fact]
    public void should_select_only_after_the_advance_callback_returns()
    {
        var registry = new DeliveryRegistry();
        var queue = new AdvanceQueue();
        var route = new SliceRoute(Role.Provider, 1, 1);
        var type = Location.MessageType;
        var output = new List<byte[]>();
        registry.Register(queue);
        registry.Bind<AdvanceQueue, int>(route, type, 80, () => true);
        registry.Offer(registry.GetBinding(route, type), type, 1, [1], 0, () => 0);
        queue.OnAdvance = () => registry.Select(80, _ => null, (_, frame) => output.Add(frame));
        registry.Advance(10);
        Assert.Empty(output);
        Assert.True(registry.IsReady);
        registry.Select(80, _ => null, (_, frame) => output.Add(frame));
        Assert.Equal(new byte[] { 1 }, Assert.Single(output));
        Assert.Equal(0, registry.Storage.PendingBytes);
    }

    [Fact]
    public void should_expire_an_unready_frame_once_during_ordered_flushes()
    {
        var manual = transport.RegisterStrategy(new ManualExpiry());
        var notice = new Notice("ordered");
        channel.BindDelivery<ManualExpiry, int>(Location.MessageType, 80);
        channel.OfferDelivery(location);
        now = 5;
        hub.RunReadyWork();
        Assert.Equal([5L], manual.Advances);
        Assert.NotNull(manual.Pending);
        now = 100;
        channel.Send(notice);
        hub.RunReadyWork();
        Assert.Equal([5L, 100L], manual.Advances);
        Assert.Null(manual.Pending);

        driver.QueuedBytes = DeliveryLimits.MaxBufferedBytes - 1;
        channel.Send(notice);
        hub.RunReadyWork();
        Assert.Equal([5L, 100L], manual.Advances);
        Assert.Equal(2, driver.ReadFrames().Count);
        Assert.False(hub.RunReadyWork());
    }

    [Theory]
    [InlineData("offer")]
    [InlineData("flush")]
    [InlineData("send")]
    public void should_advance_an_unchanged_deadline_once(string operation)
    {
        var overdue = RegisterOverdue();
        overdue.OnAdvance = () =>
        {
            if (operation == "offer")
                Assert.Equal(DeliveryStatus.Replaced, channel.OfferDelivery(location));
            else if (operation == "flush")
                channel.FlushDelivery();
            else
                channel.Send(new Notice("ordered"));
        };
        channel.OfferDelivery(location);
        hub.RunReadyWork();
        now = 10;
        Assert.True(hub.RunReadyWork());
        Assert.Equal(1, overdue.Advances);
        Assert.Equal(operation == "send" ? 1 : 0, driver.ReadFrames().Count);
        now = 11;
        Assert.False(hub.RunReadyWork());
        Assert.Equal(1, overdue.Advances);
    }

    [Fact]
    public void should_not_repeat_an_overdue_deadline_when_time_passes_before_the_flush()
    {
        var overdue = RegisterOverdue();
        overdue.OnAdvance = () =>
        {
            now++;
            channel.Send(new Notice("ordered"));
        };
        channel.OfferDelivery(location);
        now = 10;
        hub.RunReadyWork();
        Assert.Equal(1, overdue.Advances);
        Assert.Single(driver.ReadFrames());
    }

    [Fact]
    public void should_select_a_frame_offered_during_an_advance_once()
    {
        var overdue = RegisterOverdue(isReady: true);
        overdue.OnAdvance = () => channel.OfferDelivery(location);
        channel.OfferDelivery(location);
        hub.RunReadyWork();
        Assert.Equal(1, overdue.Committed);
        now = 10;
        hub.RunReadyWork();
        Assert.Equal(1, overdue.Advances);
        Assert.Equal(2, overdue.Committed);
        Assert.Equal(2, driver.ReadFrames().Count);
    }

    [Fact]
    public void should_advance_again_after_selecting_an_earlier_offer()
    {
        var queue = transport.RegisterStrategy(new AdvanceQueue());
        var advances = 0;
        queue.OnAdvance = () => advances++;
        channel.BindDelivery<AdvanceQueue, int>(Location.MessageType, 80);
        channel.OfferDelivery(new Status("other strategy", 1));
        channel.OfferDelivery(location);
        channel.OfferDelivery(location);
        now = 10;
        hub.RunReadyWork();
        Assert.Equal(2, queue.Committed);
        Assert.Equal(2, driver.ReadFrames().Count);
        Assert.Equal(2, advances);
        Assert.False(hub.RunReadyWork());
        now = 100;
        Assert.True(hub.RunReadyWork());
        Assert.Equal(2, advances);
    }

    [Fact]
    public void should_process_a_deadline_changed_by_the_final_selection()
    {
        var queue = transport.RegisterStrategy(new AdvanceQueue { SelectionDeadline = 0 });
        var advances = 0;
        queue.OnAdvance = () => advances++;
        channel.BindDelivery<AdvanceQueue, int>(Location.MessageType, 80);
        channel.OfferDelivery(location);
        now = 10;
        hub.RunReadyWork();
        Assert.Single(driver.ReadFrames());
        Assert.Equal(2, advances);
        Assert.False(hub.RunReadyWork());
    }

    [Fact]
    public void should_not_repeat_a_failed_advance_after_partial_selection()
    {
        var queue = transport.RegisterStrategy(new AdvanceQueue());
        var advances = 0;
        queue.OnAdvance = () =>
        {
            if (++advances == 1)
                throw new InvalidOperationException("advance");
        };
        channel.BindDelivery<AdvanceQueue, int>(Location.MessageType, 80);
        channel.OfferDelivery(location);
        channel.OfferDelivery(new Location(1, 1, 2));
        now = 10;
        Assert.Throws<InvalidOperationException>(() => hub.RunReadyWork());
        hub.RunReadyWork();
        now = 60;
        Assert.False(hub.RunReadyWork());
        Assert.Single(driver.ReadFrames());
        Assert.Equal(1, queue.Committed);
        Assert.Equal(1, advances);
    }

    [Fact]
    public void should_advance_only_the_remaining_frames_after_an_ordered_write()
    {
        var queue = transport.RegisterStrategy(new AdvanceQueue());
        channel.BindDelivery<AdvanceQueue, int>(Location.MessageType, 80);
        var notice = new Notice("ordered");
        var second = new Location(1, 1, 2);
        var advances = 0;
        queue.OnAdvance = () =>
        {
            if (++advances == 1)
                channel.Send(notice);
        };
        channel.OfferDelivery(new Status("other strategy", 1));
        channel.OfferDelivery(location);
        channel.OfferDelivery(second);
        now = 10;
        hub.RunReadyWork();
        Assert.False(hub.RunReadyWork());
        Assert.Equal(2, queue.Committed);
        Assert.Equal(2, advances);
        var frames = driver.ReadFrames();
        Assert.Equal(3, frames.Count);
        Assert.Contains(FixtureSetup.EncodeToHex(w => NoticeCodec.Write(w, notice)), frames[0]);
        Assert.Contains(FixtureSetup.EncodeToHex(w => LocationCodec.Write(w, location)), frames[1]);
        Assert.Contains(FixtureSetup.EncodeToHex(w => LocationCodec.Write(w, second)), frames[2]);
    }

    [Fact]
    public void should_advance_a_first_offer_made_on_an_empty_overdue_strategy()
    {
        var queue = transport.RegisterStrategy(new AdvanceQueue());
        channel.BindDelivery<AdvanceQueue, int>(Location.MessageType, 80);
        var advances = 0;
        queue.OnAdvance = () =>
        {
            if (++advances == 1)
                channel.OfferDelivery(location);
        };
        channel.OfferDelivery(new Status("one", 1));
        now = 10;
        hub.RunReadyWork();
        hub.RunReadyWork();
        Assert.Equal(1, queue.Committed);
        Assert.Equal(2, advances);
        Assert.Single(driver.ReadFrames());
        Assert.False(hub.RunReadyWork());
    }

    [Fact]
    public void should_schedule_an_immediate_offer_after_the_strategy_clears_its_deadline()
    {
        var sequence = transport.RegisterStrategy(new Sequence(deadline: 5));
        channel.BindDelivery<Sequence, int>(Location.MessageType, 80);
        sequence.OnAdvance = () =>
        {
            sequence.OnAdvance = null;
            channel.OfferDelivery(location);
        };
        channel.OfferDelivery(new Status("one", 1));
        now = 5;
        hub.RunReadyWork();
        hub.RunReadyWork();
        Assert.Equal(1, sequence.Committed);
        Assert.Single(driver.ReadFrames());
        Assert.False(hub.RunReadyWork());
    }

    [Fact]
    public void should_advance_a_sibling_again_for_a_new_offer_after_its_own_flush()
    {
        var queue = transport.RegisterStrategy(new AdvanceQueue());
        channel.BindDelivery<AdvanceQueue, int>(Location.MessageType, 80);
        var overdue = transport.RegisterStrategy(new FixedDeadline());
        queue.OnAdvance = () => channel.FlushDelivery();
        overdue.OnAdvance = () => channel.OfferDelivery(location);
        channel.OfferDelivery(location);
        now = 10;
        hub.RunReadyWork();
        hub.RunReadyWork();
        Assert.Equal(2, queue.Committed);
        Assert.Equal(2, driver.ReadFrames().Count);
        Assert.Equal(1, overdue.Advances);
        Assert.False(hub.RunReadyWork());
    }

    [Fact]
    public void should_expire_a_sibling_key_before_an_offer_during_an_advance()
    {
        var status = new Status("one", 1);
        DeliveryStatus? result = null;
        now = -90;
        channel.OfferDelivery(status);
        now = 0;
        var overdue = RegisterOverdue();
        overdue.OnAdvance = () => result = channel.OfferDelivery(status);
        channel.OfferDelivery(location);
        now = 10;
        hub.RunReadyWork();
        Assert.Equal(DeliveryStatus.Stored, result);
        Assert.Equal(1, strategy.GetStats().Expired);
        now = 109;
        Assert.False(hub.RunReadyWork());
        now = 110;
        Assert.True(hub.RunReadyWork());
        Assert.Equal(2, strategy.GetStats().Expired);
        Assert.Equal(1, overdue.Advances);
    }

    [Theory]
    [InlineData(1)]
    [InlineData(2)]
    public void should_deliver_a_new_immediate_deadline_created_during_an_advance(int count)
    {
        var sequence = transport.RegisterStrategy(new Sequence());
        channel.BindDelivery<Sequence, int>(Location.MessageType, 80);
        var overdue = transport.RegisterStrategy(new FixedDeadline());
        overdue.OnAdvance = () =>
        {
            for (var i = 0; i < count; i++)
                channel.OfferDelivery(location);
        };
        channel.OfferDelivery(new Status("one", 1));
        for (now = 10; now < 30; now++)
            hub.RunReadyWork();
        Assert.Equal(1, overdue.Advances);
        Assert.Equal(count, sequence.Committed);
        Assert.Equal(count, driver.ReadFrames().Count);
    }

    [Fact]
    public void should_keep_sibling_deadlines_after_an_advance_throws()
    {
        var overdue = RegisterOverdue();
        overdue.OnAdvance = () => throw new InvalidOperationException("advance");
        channel.OfferDelivery(new Status("one", 1));
        now = 10;
        Assert.Throws<InvalidOperationException>(() => hub.RunReadyWork());
        overdue.OnAdvance = null;
        now = 99;
        Assert.False(hub.RunReadyWork());
        now = 100;
        Assert.True(hub.RunReadyWork());
        Assert.Equal(1, strategy.GetStats().Expired);
        Assert.Equal(1, overdue.Advances);
    }
}
