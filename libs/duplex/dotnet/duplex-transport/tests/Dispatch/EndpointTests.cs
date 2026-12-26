using Typeport.Duplex.Integration;
using BinaryReader = Typeport.Typecast.Binary.Read.BinaryReader;

namespace Typeport.Duplex.Tests.Dispatch;

public class EndpointTests : EndpointSetup
{
    [Fact]
    public void should_keep_marks_and_dispatch_construction_private_to_transport()
    {
        Assert.Empty(typeof(EndpointDispatch).GetConstructors());
        Assert.Empty(typeof(FragmentMark).GetConstructors());
        Assert.Empty(typeof(FragmentMark).GetProperties());
        Assert.Empty(typeof(EndpointDispatch).GetProperties());
        Assert.True(typeof(InboundSlice).IsByRefLike);
    }

    [Fact]
    public void should_refuse_mutations_off_the_owner()
    {
        var mark = first.Reserve()!;
        Action[] operations =
        [
            () => first.Reserve(),
            () => first.Release(mark),
            () => first.Enqueue(() => events.Add("task")),
            () =>
                first.Enqueue(
                    new CallbackWork(() => events.Add("work")),
                    new Frame(FrameKind.Message)
                ),
            first.ResumeDispatch,
        ];
        var failures = new List<Exception?>();
        var thread = new Thread(() =>
        {
            foreach (var operation in operations)
                failures.Add(Record.Exception(operation));
        });
        thread.Start();
        thread.Join();
        Assert.All(failures, error => Assert.IsType<InvalidOperationException>(error));
        first.Release(mark);
        hub.RunReadyWork();
        Assert.Empty(events);
    }

    [Fact]
    public void should_accept_only_the_first_completion_from_the_reserving_registration()
    {
        var mark = first.Reserve()!;
        second.Enqueue(() => events.Add("later"));
        second.Enqueue(
            new CallbackWork(() => events.Add("foreign")),
            new Frame(FrameKind.Message),
            mark
        );
        second.Release(mark);
        hub.RunReadyWork();
        Assert.Empty(events);

        first.Enqueue(
            new CallbackWork(() => events.Add("first")),
            new Frame(FrameKind.Message),
            mark
        );
        first.Enqueue(
            new CallbackWork(() => events.Add("duplicate")),
            new Frame(FrameKind.Message),
            mark
        );
        first.Release(mark);
        hub.RunReadyWork();
        Assert.Equal(["first", "later", "foreign", "duplicate"], events);
    }

    [Fact]
    public void should_ignore_a_released_mark_still_waiting_for_an_earlier_fragment()
    {
        var before = first.Reserve()!;
        var mark = second.Reserve()!;
        first.Enqueue(() => events.Add("later"));
        second.Enqueue(
            new CallbackWork(() => events.Add("middle")),
            new Frame(FrameKind.Message),
            mark
        );
        second.Release(mark);
        second.Enqueue(
            new CallbackWork(() => events.Add("last")),
            new Frame(FrameKind.Message),
            mark
        );
        first.Release(before);
        hub.RunReadyWork();
        Assert.Equal(["middle", "later", "last"], events);
    }

    [Fact]
    public void should_revoke_all_marks_and_work_only_for_the_detached_registration()
    {
        var mark = first.Reserve()!;
        first.Enqueue(
            new CallbackWork(() => events.Add("marked")),
            new Frame(FrameKind.Message),
            mark
        );
        second.Enqueue(() => events.Add("before"));
        first.Reserve();
        var remaining = second.Reserve()!;
        first.Reserve();
        first.Enqueue(() => events.Add("blocked"));
        second.Enqueue(() => events.Add("after"));
        first.Revoke();
        first.Revoke();
        first.Release(mark);
        first.Enqueue(() => events.Add("late"));
        Assert.Null(first.Reserve());
        hub.RunReadyWork();
        Assert.Equal(["before"], events);

        var replacement = new EndpointDispatch(hub, transport.Order);
        replacement.Enqueue(() => events.Add("replacement"));
        second.Release(remaining);
        hub.RunReadyWork();
        Assert.Equal(["before", "after", "replacement"], events);
    }

    [Fact]
    public void should_charge_revoked_entries_against_the_turn_and_resume_reads_after_draining()
    {
        first.Enqueue(first.Revoke);
        for (var index = 0; index < 4096; index++)
            first.Enqueue(() => events.Add("revoked"));
        second.Enqueue(() => events.Add("last"));
        hub.RunReadyWork(1024, TimeSpan.FromSeconds(1));
        Assert.Equal(["pause"], driver.Events);
        Assert.Empty(events);
        hub.RunReadyWork();
        Assert.Equal(["pause", "resume"], driver.Events);
        Assert.Equal(["last"], events);
    }

    [Fact]
    public void should_preserve_work_ownership_after_compacting_a_sparse_record()
    {
        var mark = second.Reserve()!;
        var frame = new Frame(FrameKind.Message)
        {
            Body = new BinaryReader(new byte[300_000], 0, 1),
        };
        first.Enqueue(() => events.Add("revoked"), frame);
        second.Enqueue(() => events.Add("last"));
        second.Release(mark);
        Assert.Single(frame.Body.Buffer);
        first.Revoke();
        hub.RunReadyWork();
        Assert.Equal(["last"], events);
    }

    [Theory]
    [InlineData(true)]
    [InlineData(false)]
    public void should_cancel_only_the_blocking_endpoints_wait(bool duringRegistration)
    {
        driver.QueuedBytes = 1 << 24;
        if (duringRegistration)
            driver.OnRequest = first.Revoke;
        first.Enqueue(
            new CallbackWork(() => events.Add("blocked"), () => true),
            new Frame(FrameKind.Message)
        );
        second.Enqueue(() => events.Add("later"));
        hub.RunReadyWork();
        if (!duringRegistration)
        {
            second.ResumeDispatch();
            new EndpointDispatch(hub, transport.Order).Revoke();
            hub.RunReadyWork();
            Assert.Empty(events);
            Assert.True(transport.Writer.IsWaitingForCapacity);
            first.Revoke();
            hub.RunReadyWork();
        }
        Assert.Equal(1, driver.NotificationRequests);
        Assert.False(transport.Writer.IsWaitingForCapacity);
        Assert.Equal(["later"], events);
    }

    [Fact]
    public void should_release_the_original_charge_if_a_revoked_frame_reader_changes()
    {
        var mark = second.Reserve()!;
        var frame = new Frame(FrameKind.Message) { Body = new BinaryReader(new byte[1_100_000]) };
        first.Enqueue(() => events.Add("revoked"), frame);
        second.Enqueue(() => events.Add("last"));
        second.Release(mark);
        Assert.Equal(["pause"], driver.Events);
        first.Revoke();
        frame.Body = new BinaryReader([1]);
        hub.RunReadyWork();
        Assert.Equal(["pause", "resume"], driver.Events);
        Assert.Equal(["last"], events);
    }

    [Theory]
    [InlineData(1)]
    [InlineData(3)]
    public void should_release_a_failed_readiness_check_and_continue_other_work(int failureCheck)
    {
        driver.QueuedBytes = 1 << 24;
        var failure = new InvalidOperationException();
        var checks = 0;
        first.Enqueue(
            new CallbackWork(
                () => events.Add("failed"),
                () => ++checks == failureCheck ? throw failure : true
            ),
            new Frame(FrameKind.Message)
        );
        second.Enqueue(() => events.Add("later"));
        Assert.Same(failure, Assert.Throws<InvalidOperationException>(() => hub.RunReadyWork()));
        Assert.False(transport.Writer.IsWaitingForCapacity);
        hub.RunReadyWork();
        Assert.Equal(["later"], events);
    }

    [Fact]
    public void should_skip_a_revoked_capacity_check_without_registering_a_wait()
    {
        driver.QueuedBytes = 1 << 24;
        first.Enqueue(
            new CallbackWork(
                () => events.Add("revoked"),
                () =>
                {
                    first.Revoke();
                    return true;
                }
            ),
            new Frame(FrameKind.Message)
        );
        second.Enqueue(() => events.Add("later"));
        hub.RunReadyWork();
        Assert.Equal(0, driver.NotificationRequests);
        Assert.Equal(["later"], events);
    }

    [Fact]
    public void should_check_the_deadline_again_after_readiness()
    {
        var initial = true;
        first.Enqueue(
            new CallbackWork(
                () => events.Add("dispatch"),
                () =>
                {
                    if (initial)
                    {
                        initial = false;
                        now++;
                    }
                    return true;
                }
            ),
            new Frame(FrameKind.Message)
        );
        hub.RunReadyWork(1, TimeSpan.FromMilliseconds(1));
        Assert.Empty(events);
        hub.RunReadyWork();
        Assert.Equal(["dispatch"], events);
    }
}
