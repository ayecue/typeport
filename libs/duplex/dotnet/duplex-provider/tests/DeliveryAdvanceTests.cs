using Typeport.Duplex.Internal.Frames;
using Typeport.Duplex.Internal.Network;
using Typeport.Duplex.Strategy;
using Typeport.Duplex.TestSupport;
using Typeport.Duplex.TestSupport.Tracking.Provider;

namespace Typeport.Duplex.Tests;

public class DeliveryAdvanceTests
{
    [Fact]
    public void should_finish_a_selection_when_the_strategy_writes_an_ordered_frame_on_the_same_peer()
    {
        var fixture = new AdvanceSetup();
        var strategy = fixture.transport.RegisterStrategy(new FirstValue());
        var notice = new Notice("next");
        var second = new Location(0, 0, 2);
        fixture.channel.BindDelivery<FirstValue, int>(Location.MessageType, 80);
        fixture.channel.SubmitDelivery(AdvanceSetup.location);
        Selection? result = null;
        strategy.OnSelection = () =>
        {
            strategy.OnSelection = null;
            fixture.channel.Send(notice);
            fixture.channel.SubmitDelivery(second);
            result = strategy.LastSelection!(strategy.Pending!);
        };

        fixture.hub.RunReadyWork();
        Assert.Equal(Selection.Full, result);
        Assert.Equal(2, strategy.Committed);
        var firstBody = FixtureSetup.EncodeToHex(w =>
            LocationCodec.Write(w, AdvanceSetup.location)
        );
        var noticeBody = FixtureSetup.EncodeToHex(w => NoticeCodec.Write(w, notice));
        var secondBody = FixtureSetup.EncodeToHex(w => LocationCodec.Write(w, second));
        Assert.Equal(
            [
                $"Message(type {Location.MessageType.Id}, id none, body {firstBody})",
                $"Message(type {Notice.MessageType.Id}, id none, body {noticeBody})",
                $"Message(type {Location.MessageType.Id}, id none, body {secondBody})",
            ],
            fixture.driver.ReadFrames()
        );
    }

    [Theory]
    [InlineData(true)]
    [InlineData(false)]
    public void should_isolate_a_replacement_route_during_selection(bool clear)
    {
        var registry = new DeliveryRegistry();
        var route = new SliceRoute(Role.Provider, 1, 1);
        var type = Location.MessageType;
        var strategy = new FirstValue();
        var outbox = new Outbox();
        var output = new List<byte>();
        registry.Register(strategy);
        registry.Bind<FirstValue, int>(route, type, 80, () => true);
        registry.Submit(registry.GetBinding(route, type), type, 1, [1, 1, 1], 0, () => 0);
        strategy.OnSelection = () =>
        {
            var include = strategy.LastSelection!;
            strategy.OnSelection = null;
            if (clear)
                registry.Clear();
            else
                registry.Release(route);
            registry.Bind<FirstValue, int>(route, type, 80, () => true);
            registry.Submit(registry.GetBinding(route, type), type, 1, [2], 0, () => 0);
            outbox.Frames.WriteRaw(new byte[10]);
            registry.Select(80, _ => outbox, (_, frame) => output.Add(frame[0]));
            Assert.Equal(Selection.Blocked, include(strategy.Pending!));
        };

        registry.Select(80, _ => null, (_, frame) => output.Add(frame[0]));
        Assert.Equal([1], output);
        Assert.Equal(1, registry.Storage.PendingBytes);
        outbox.AdvanceSendPosition(10);
        outbox.Frames.WriteByte(3);
        registry.Select(80, _ => outbox, (_, frame) => output.Add(frame[0]));
        Assert.Equal([1, 2], output);
        Assert.Equal(0, registry.Storage.PendingBytes);
    }

    [Fact]
    public void should_wait_for_the_ordered_bytes_across_counter_rollover()
    {
        var registry = new DeliveryRegistry();
        var route = new SliceRoute(Role.Provider, 1, 1);
        var limits = new SnapshotLimits(3, 240, 80);
        var options = new SnapshotOptions(limits, 100);
        registry.Register(new SnapshotStrategy(limits));
        registry.Bind<SnapshotStrategy, SnapshotOptions>(
            route,
            Location.MessageType,
            options,
            () => true
        );
        var binding = registry.GetBinding(route, Location.MessageType);
        var frame = new PendingDelivery(binding, 1, [1]);
        Assert.True(frame.IsBlockedByOrderedOutput(long.MaxValue - 1, 3));
        Assert.True(frame.IsBlockedByOrderedOutput(long.MinValue, 11));
        Assert.False(frame.IsBlockedByOrderedOutput(long.MinValue + 1, 10));
        Assert.False(frame.IsBlockedByOrderedOutput(long.MinValue + 2, 9));
    }

    [Theory]
    [InlineData(1u)]
    [InlineData(2u)]
    public void should_preserve_order_across_message_types_and_replacements(uint connection)
    {
        var registry = new DeliveryRegistry();
        var route = new SliceRoute(Role.Provider, 1, 1);
        var other = new SliceRoute(Role.Provider, 1, connection);
        var limits = new SnapshotLimits(3, 240, 80);
        var options = new SnapshotOptions(limits, 100);
        var ordered = new Outbox();
        var sent = new List<byte>();
        registry.Register(new SnapshotStrategy(limits));
        registry.Bind<SnapshotStrategy, SnapshotOptions>(
            route,
            Location.MessageType,
            options,
            () => true
        );
        registry.Bind<SnapshotStrategy, SnapshotOptions>(
            other,
            Status.MessageType,
            options,
            () => true
        );
        var first = registry.GetBinding(route, Location.MessageType);
        var second = registry.GetBinding(other, Status.MessageType);
        registry.Submit(first, Location.MessageType, 1, [1, 1, 1], 0, () => 0);
        registry.Submit(second, Status.MessageType, 1, [2], 0, () => 0);
        registry.Flush(route);
        if (!other.Equals(route))
            registry.Flush(other);
        ordered.Frames.WriteRaw(new byte[10]);
        ordered.Append(route, 10, 0);
        registry.Select(80, _ => ordered, (_, frame) => sent.Add(frame[0]));
        Assert.Empty(sent);

        ordered.AdvanceSendPosition(10);
        ordered.Frames.WriteRaw(new byte[20]);
        ordered.Append(other, 30, 10);
        registry.Select(
            80,
            _ => ordered,
            (target, frame) =>
            {
                ordered.AppendDelivery(target, frame, true);
                sent.Add(frame[0]);
            }
        );
        Assert.Equal(
            DeliveryStatus.Replaced,
            registry.Submit(second, Status.MessageType, 1, [3, 3], 1, () => 0)
        );
        ordered.AdvanceSendPosition(12);
        registry.Select(80, _ => ordered, (_, frame) => sent.Add(frame[0]));
        Assert.Equal([1], sent);
        Assert.Equal(2, registry.Storage.PendingBytes);

        ordered.AdvanceSendPosition(13);
        registry.Select(80, _ => ordered, (_, frame) => sent.Add(frame[0]));
        Assert.Equal([1, 3], sent);
        Assert.Equal(0, registry.Storage.PendingBytes);
    }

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
        registry.Submit(registry.GetBinding(route, type), type, 1, [1], 0, () => 0);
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
        var fixture = new AdvanceSetup();
        var manual = fixture.transport.RegisterStrategy(new ManualExpiry());
        var notice = new Notice("ordered");
        fixture.channel.BindDelivery<ManualExpiry, int>(Location.MessageType, 80);
        fixture.channel.SubmitDelivery(AdvanceSetup.location);
        fixture.now = 5;
        fixture.hub.RunReadyWork();
        Assert.Equal([5L], manual.Advances);
        Assert.NotNull(manual.Pending);
        fixture.now = 100;
        fixture.channel.Send(notice);
        fixture.hub.RunReadyWork();
        Assert.Equal([5L, 100L], manual.Advances);
        Assert.Null(manual.Pending);

        fixture.driver.QueuedBytes = DeliveryLimits.MaxBufferedBytes - 1;
        fixture.channel.Send(notice);
        fixture.hub.RunReadyWork();
        Assert.Equal([5L, 100L], manual.Advances);
        Assert.Equal(2, fixture.driver.ReadFrames().Count);
        Assert.False(fixture.hub.RunReadyWork());
    }

    [Theory]
    [InlineData("submit")]
    [InlineData("flush")]
    [InlineData("send")]
    public void should_advance_an_unchanged_deadline_once(string operation)
    {
        var fixture = new AdvanceSetup();
        var overdue = fixture.RegisterOverdue();
        overdue.OnAdvance = () =>
        {
            if (operation == "submit")
                Assert.Equal(
                    DeliveryStatus.Replaced,
                    fixture.channel.SubmitDelivery(AdvanceSetup.location)
                );
            else if (operation == "flush")
                fixture.channel.FlushDelivery();
            else
                fixture.channel.Send(new Notice("ordered"));
        };
        fixture.channel.SubmitDelivery(AdvanceSetup.location);
        fixture.hub.RunReadyWork();
        fixture.now = 10;
        Assert.True(fixture.hub.RunReadyWork());
        Assert.Equal(1, overdue.Advances);
        Assert.Equal(operation == "send" ? 1 : 0, fixture.driver.ReadFrames().Count);
        fixture.now = 11;
        Assert.False(fixture.hub.RunReadyWork());
        Assert.Equal(1, overdue.Advances);
    }

    [Fact]
    public void should_not_repeat_an_overdue_deadline_when_time_passes_before_the_flush()
    {
        var fixture = new AdvanceSetup();
        var overdue = fixture.RegisterOverdue();
        overdue.OnAdvance = () =>
        {
            fixture.now++;
            fixture.channel.Send(new Notice("ordered"));
        };
        fixture.channel.SubmitDelivery(AdvanceSetup.location);
        fixture.now = 10;
        fixture.hub.RunReadyWork();
        Assert.Equal(1, overdue.Advances);
        Assert.Single(fixture.driver.ReadFrames());
    }

    [Fact]
    public void should_select_a_frame_submitted_during_an_advance_once()
    {
        var fixture = new AdvanceSetup();
        var overdue = fixture.RegisterOverdue(isReady: true);
        overdue.OnAdvance = () => fixture.channel.SubmitDelivery(AdvanceSetup.location);
        fixture.channel.SubmitDelivery(AdvanceSetup.location);
        fixture.hub.RunReadyWork();
        Assert.Equal(1, overdue.Committed);
        fixture.now = 10;
        fixture.hub.RunReadyWork();
        Assert.Equal(1, overdue.Advances);
        Assert.Equal(2, overdue.Committed);
        Assert.Equal(2, fixture.driver.ReadFrames().Count);
    }

    [Fact]
    public void should_advance_again_after_selecting_an_earlier_submission()
    {
        var fixture = new AdvanceSetup();
        var queue = fixture.transport.RegisterStrategy(new AdvanceQueue());
        var advances = 0;
        queue.OnAdvance = () => advances++;
        fixture.channel.BindDelivery<AdvanceQueue, int>(Location.MessageType, 80);
        fixture.channel.SubmitDelivery(new Status("other strategy", 1));
        fixture.channel.SubmitDelivery(AdvanceSetup.location);
        fixture.channel.SubmitDelivery(AdvanceSetup.location);
        fixture.now = 10;
        fixture.hub.RunReadyWork();
        Assert.Equal(2, queue.Committed);
        Assert.Equal(2, fixture.driver.ReadFrames().Count);
        Assert.Equal(2, advances);
        Assert.False(fixture.hub.RunReadyWork());
        fixture.now = 100;
        Assert.True(fixture.hub.RunReadyWork());
        Assert.Equal(2, advances);
    }

    [Fact]
    public void should_process_a_deadline_changed_by_the_final_selection()
    {
        var fixture = new AdvanceSetup();
        var queue = fixture.transport.RegisterStrategy(new AdvanceQueue { SelectionDeadline = 0 });
        var advances = 0;
        queue.OnAdvance = () => advances++;
        fixture.channel.BindDelivery<AdvanceQueue, int>(Location.MessageType, 80);
        fixture.channel.SubmitDelivery(AdvanceSetup.location);
        fixture.now = 10;
        fixture.hub.RunReadyWork();
        Assert.Single(fixture.driver.ReadFrames());
        Assert.Equal(2, advances);
        Assert.False(fixture.hub.RunReadyWork());
    }

    [Fact]
    public void should_not_repeat_a_failed_advance_after_partial_selection()
    {
        var fixture = new AdvanceSetup();
        var queue = fixture.transport.RegisterStrategy(new AdvanceQueue());
        var advances = 0;
        queue.OnAdvance = () =>
        {
            if (++advances == 1)
                throw new InvalidOperationException("advance");
        };
        fixture.channel.BindDelivery<AdvanceQueue, int>(Location.MessageType, 80);
        fixture.channel.SubmitDelivery(AdvanceSetup.location);
        fixture.channel.SubmitDelivery(new Location(1, 1, 2));
        fixture.now = 10;
        Assert.Throws<InvalidOperationException>(() => fixture.hub.RunReadyWork());
        fixture.hub.RunReadyWork();
        fixture.now = 60;
        Assert.False(fixture.hub.RunReadyWork());
        Assert.Single(fixture.driver.ReadFrames());
        Assert.Equal(1, queue.Committed);
        Assert.Equal(1, advances);
    }

    [Fact]
    public void should_advance_only_the_remaining_frames_after_an_ordered_write()
    {
        var fixture = new AdvanceSetup();
        var queue = fixture.transport.RegisterStrategy(new AdvanceQueue());
        fixture.channel.BindDelivery<AdvanceQueue, int>(Location.MessageType, 80);
        var notice = new Notice("ordered");
        var second = new Location(1, 1, 2);
        var advances = 0;
        queue.OnAdvance = () =>
        {
            if (++advances == 1)
                fixture.channel.Send(notice);
        };
        fixture.channel.SubmitDelivery(new Status("other strategy", 1));
        fixture.channel.SubmitDelivery(AdvanceSetup.location);
        fixture.channel.SubmitDelivery(second);
        fixture.now = 10;
        fixture.hub.RunReadyWork();
        Assert.False(fixture.hub.RunReadyWork());
        Assert.Equal(2, queue.Committed);
        Assert.Equal(2, advances);
        var frames = fixture.driver.ReadFrames();
        Assert.Equal(3, frames.Count);
        Assert.Contains(FixtureSetup.EncodeToHex(w => NoticeCodec.Write(w, notice)), frames[0]);
        Assert.Contains(
            FixtureSetup.EncodeToHex(w => LocationCodec.Write(w, AdvanceSetup.location)),
            frames[1]
        );
        Assert.Contains(FixtureSetup.EncodeToHex(w => LocationCodec.Write(w, second)), frames[2]);
    }

    [Fact]
    public void should_advance_a_first_submission_made_on_an_empty_overdue_strategy()
    {
        var fixture = new AdvanceSetup();
        var queue = fixture.transport.RegisterStrategy(new AdvanceQueue());
        fixture.channel.BindDelivery<AdvanceQueue, int>(Location.MessageType, 80);
        var advances = 0;
        queue.OnAdvance = () =>
        {
            if (++advances == 1)
                fixture.channel.SubmitDelivery(AdvanceSetup.location);
        };
        fixture.channel.SubmitDelivery(new Status("one", 1));
        fixture.now = 10;
        fixture.hub.RunReadyWork();
        fixture.hub.RunReadyWork();
        Assert.Equal(1, queue.Committed);
        Assert.Equal(2, advances);
        Assert.Single(fixture.driver.ReadFrames());
        Assert.False(fixture.hub.RunReadyWork());
    }

    [Fact]
    public void should_schedule_an_immediate_submission_after_the_strategy_clears_its_deadline()
    {
        var fixture = new AdvanceSetup();
        var sequence = fixture.transport.RegisterStrategy(new Sequence(deadline: 5));
        fixture.channel.BindDelivery<Sequence, int>(Location.MessageType, 80);
        sequence.OnAdvance = () =>
        {
            sequence.OnAdvance = null;
            fixture.channel.SubmitDelivery(AdvanceSetup.location);
        };
        fixture.channel.SubmitDelivery(new Status("one", 1));
        fixture.now = 5;
        fixture.hub.RunReadyWork();
        fixture.hub.RunReadyWork();
        Assert.Equal(1, sequence.Committed);
        Assert.Single(fixture.driver.ReadFrames());
        Assert.False(fixture.hub.RunReadyWork());
    }

    [Fact]
    public void should_advance_a_sibling_again_for_a_new_submission_after_its_own_flush()
    {
        var fixture = new AdvanceSetup();
        var queue = fixture.transport.RegisterStrategy(new AdvanceQueue());
        fixture.channel.BindDelivery<AdvanceQueue, int>(Location.MessageType, 80);
        var overdue = fixture.transport.RegisterStrategy(new FixedDeadline());
        queue.OnAdvance = () => fixture.channel.FlushDelivery();
        overdue.OnAdvance = () => fixture.channel.SubmitDelivery(AdvanceSetup.location);
        fixture.channel.SubmitDelivery(AdvanceSetup.location);
        fixture.now = 10;
        fixture.hub.RunReadyWork();
        fixture.hub.RunReadyWork();
        Assert.Equal(2, queue.Committed);
        Assert.Equal(2, fixture.driver.ReadFrames().Count);
        Assert.Equal(1, overdue.Advances);
        Assert.False(fixture.hub.RunReadyWork());
    }

    [Fact]
    public void should_expire_a_sibling_key_before_a_submission_during_an_advance()
    {
        var fixture = new AdvanceSetup();
        var status = new Status("one", 1);
        DeliveryStatus? result = null;
        fixture.now = -90;
        fixture.channel.SubmitDelivery(status);
        fixture.now = 0;
        var overdue = fixture.RegisterOverdue();
        overdue.OnAdvance = () => result = fixture.channel.SubmitDelivery(status);
        fixture.channel.SubmitDelivery(AdvanceSetup.location);
        fixture.now = 10;
        fixture.hub.RunReadyWork();
        Assert.Equal(DeliveryStatus.Stored, result);
        Assert.Equal(1, fixture.strategy.GetStats().Expired);
        fixture.now = 109;
        Assert.False(fixture.hub.RunReadyWork());
        fixture.now = 110;
        Assert.True(fixture.hub.RunReadyWork());
        Assert.Equal(2, fixture.strategy.GetStats().Expired);
        Assert.Equal(1, overdue.Advances);
    }

    [Theory]
    [InlineData(1)]
    [InlineData(2)]
    public void should_deliver_a_new_immediate_deadline_created_during_an_advance(int count)
    {
        var fixture = new AdvanceSetup();
        var sequence = fixture.transport.RegisterStrategy(new Sequence());
        fixture.channel.BindDelivery<Sequence, int>(Location.MessageType, 80);
        var overdue = fixture.transport.RegisterStrategy(new FixedDeadline());
        overdue.OnAdvance = () =>
        {
            for (var i = 0; i < count; i++)
                fixture.channel.SubmitDelivery(AdvanceSetup.location);
        };
        fixture.channel.SubmitDelivery(new Status("one", 1));
        for (fixture.now = 10; fixture.now < 30; fixture.now++)
            fixture.hub.RunReadyWork();
        Assert.Equal(1, overdue.Advances);
        Assert.Equal(count, sequence.Committed);
        Assert.Equal(count, fixture.driver.ReadFrames().Count);
    }

    [Fact]
    public void should_keep_sibling_deadlines_after_an_advance_throws()
    {
        var fixture = new AdvanceSetup();
        var overdue = fixture.RegisterOverdue();
        overdue.OnAdvance = () => throw new InvalidOperationException("advance");
        fixture.channel.SubmitDelivery(new Status("one", 1));
        fixture.now = 10;
        Assert.Throws<InvalidOperationException>(() => fixture.hub.RunReadyWork());
        overdue.OnAdvance = null;
        fixture.now = 99;
        Assert.False(fixture.hub.RunReadyWork());
        fixture.now = 100;
        Assert.True(fixture.hub.RunReadyWork());
        Assert.Equal(1, fixture.strategy.GetStats().Expired);
        Assert.Equal(1, overdue.Advances);
    }
}
