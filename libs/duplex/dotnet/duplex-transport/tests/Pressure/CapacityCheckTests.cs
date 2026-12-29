using Typeport.Duplex.Integration;
using Typeport.Duplex.Strategy;

namespace Typeport.Duplex.Tests.Pressure;

public class CapacityCheckTests : RouteSetup
{
    [Fact]
    public void should_resume_each_endpoint_once_in_its_original_order()
    {
        var first = AttachRoute(1, () => names.Add("first"));
        var second = AttachRoute(2, () => names.Add("second"));
        first.ScheduleCapacityCheck();
        first.ScheduleCapacityCheck();
        second.ScheduleCapacityCheck();
        first.ScheduleCapacityCheck();

        RunWakeup();

        Assert.Equal(["first", "second"], names);
        Assert.False(transport.Writer.IsWaitingForCapacity);
        RunWakeup();
        Assert.Equal(["first", "second"], names);
    }

    [Fact]
    public void should_check_each_waiter_once_per_priority_scan()
    {
        var queries = 0;
        var waiting = AttachRoute(
            1,
            needsCapacity: () =>
            {
                Assert.InRange(++queries, 1, 2);
                return false;
            }
        );
        waiting.ScheduleCapacityCheck();
        waiting.ScheduleCapacityCheck();

        // The turn is checked both before and after the driver's byte query.
        Assert.True(AttachRoute(2).HasCapacity());
        Assert.Equal(2, queries);
    }

    [Theory]
    [InlineData(true)]
    [InlineData(false)]
    public void should_respect_a_sibling_after_a_waiter_cancels_itself(bool duringByteQuery)
    {
        var sender = AttachRoute(1);
        var ready = !duringByteQuery;
        EndpointRoute? first = null;
        first = AttachRoute(
            2,
            needsCapacity: () =>
            {
                if (ready)
                    first!.CancelCapacityCheck();
                return false;
            }
        );
        var sibling = AttachRoute(3, () => names.Add("sibling"), () => ready);
        first.ScheduleCapacityCheck();
        sibling.ScheduleCapacityCheck();
        driver.OnCapacity = () => ready = true;

        Assert.False(TryWrite(sender, 0xA1));
        RunWakeup();
        Assert.Equal(["sibling"], names);
        Assert.True(TryWrite(sender, 0xA2));
        Assert.Equal(new byte[] { 0xA2 }, FlushValues());
    }

    [Theory]
    [InlineData(false)]
    [InlineData(true)]
    public void should_charge_a_nested_write_before_admitting_the_next_frame(bool flush)
    {
        var sender = AttachRoute(1);
        var other = AttachRoute(2);
        driver.QueuedBytes = DeliveryLimits.MaxBufferedBytes - 1;
        driver.HasStalledPeer = flush;
        ReenterCheck(
            false,
            () =>
            {
                Assert.True(TryWrite(other, 0xA2));
                if (flush)
                    other.FlushAll();
            }
        );

        Assert.False(TryWrite(sender, 0xA1));
        Assert.Equal(1, transport.Writer.FrameNumber);
        Assert.Equal(new byte[] { 0xA2 }, FlushValues());
        driver.QueuedBytes = 0;
        Assert.True(sender.HasCapacity());
    }

    [Fact]
    public void should_charge_a_nested_write_before_accepting_a_strategy_submission()
    {
        var sender = AttachRoute(1);
        var other = AttachRoute(2);
        var strategy = new SelectionStrategy();
        transport.RegisterStrategy(strategy);
        var type = new MessageType("Position", 0, 0, Role.Client, 100, null);
        sender.Bind<SelectionStrategy, int>(1, type, 100, () => true);
        var target = sender.GetDeliveryTarget(1, type);
        driver.QueuedBytes = DeliveryLimits.MaxBufferedBytes - 3;
        ReenterCheck(false, () => Assert.True(TryWrite(other, 0xA2)));

        var error = Assert.Throws<ChannelException>(() => target.Submit(1, [0, 1, 1]));
        Assert.Equal(ErrorCode.Overload, error.Code);
        Assert.False(strategy.IsReady);
        Assert.Equal(0, transport.Writer.StrategyBytes);
        Assert.Equal(new byte[] { 0xA2 }, FlushValues());
    }

    [Fact]
    public void should_preserve_the_turn_of_a_check_repeated_during_a_wakeup()
    {
        EndpointRoute? second = null;
        var first = AttachRoute(
            1,
            () =>
            {
                names.Add("first");
                second!.ScheduleCapacityCheck();
            }
        );
        second = AttachRoute(2, () => names.Add("second"));
        first.ScheduleCapacityCheck();
        second.ScheduleCapacityCheck();

        RunWakeup();

        Assert.Equal(["first", "second"], names);
        Assert.False(transport.Writer.IsWaitingForCapacity);
    }

    [Fact]
    public void should_remove_a_repeated_check_and_accept_a_later_one()
    {
        var route = AttachRoute(1, () => names.Add("resumed"));
        route.ScheduleCapacityCheck();
        route.ScheduleCapacityCheck();
        route.CancelCapacityCheck();

        Assert.False(transport.Writer.IsWaitingForCapacity);
        RunWakeup();
        Assert.Empty(names);

        route.ScheduleCapacityCheck();
        RunWakeup();
        Assert.Equal(["resumed"], names);
    }

    [Fact]
    public void should_defer_a_check_repeated_by_its_own_callback_to_the_next_wakeup()
    {
        EndpointRoute? route = null;
        route = AttachRoute(
            1,
            () =>
            {
                names.Add("resumed");
                if (names.Count > 1)
                    return;
                route!.ScheduleCapacityCheck();
                route.ScheduleCapacityCheck();
            }
        );
        route.ScheduleCapacityCheck();

        RunWakeup();
        Assert.Equal(["resumed"], names);
        Assert.True(transport.Writer.IsWaitingForCapacity);

        RunWakeup();
        Assert.Equal(["resumed", "resumed"], names);
        Assert.False(transport.Writer.IsWaitingForCapacity);
    }
}
