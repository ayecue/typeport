using static Typeport.Duplex.Tests.HubTestLimits;

namespace Typeport.Duplex.Tests.Scheduling;

public class StopTests
{
    [Fact]
    public void should_stop_a_timer_that_schedules_itself()
    {
        var hub = new Hub(() => 0);
        var count = 0;
        void Repeat()
        {
            count++;
            hub.Schedule(0, Repeat);
        }
        hub.Schedule(0, Repeat);
        hub.Post(() => { });
        hub.Stop();
        hub.RunReadyWork(10, TimeSpan.MaxValue);
        Assert.Equal(1, count);
        Assert.False(hub.RunReadyWork(1, TimeSpan.MaxValue));
    }

    [Theory]
    [InlineData(true)]
    [InlineData(false)]
    public void should_discard_all_work_after_a_reentrant_final_action(bool fromFlush)
    {
        var hub = new Hub();
        var turns = new List<string>();
        var first = new ScheduledTransport("first", turns);
        var second = new ScheduledTransport("second", turns);
        void Stop()
        {
            Assert.True(hub.StopAsync(() => turns.Add("final")).IsCompletedSuccessfully);
            hub.HandleWrite(second);
            hub.BeginReceive();
            hub.AddTransportWithWork(second);
            hub.EndReceive();
        }
        hub.HandleWrite(first);
        hub.HandleWrite(second);
        if (fromFlush)
            first.OnFlush = Stop;
        else
            hub.Post(Stop);
        hub.RunReadyWork();
        Assert.Equal(fromFlush ? ["first", "final"] : new[] { "final" }, turns);
        Assert.False(first.HasFlushRequest);
        Assert.False(second.HasFlushRequest);
        Assert.False(hub.RunReadyWork());
    }

    [Fact]
    public async Task should_wait_for_dedicated_exit_and_preserve_both_stop_failures()
    {
        var hub = new Hub();
        var callbackFailure = new ApplicationException("callback");
        var finalFailure = new ApplicationException("final");
        using var release = new ManualResetEventSlim();
        using var entered = new ManualResetEventSlim();
        hub.StopToken.Register(() => throw callbackFailure);
        hub.StopToken.Register(hub.Stop);
        var thread = hub.Start();
        var stop = hub.StopAsync(() =>
        {
            entered.Set();
            release.Wait(WaitLimit);
            throw finalFailure;
        });
        try
        {
            Assert.True(entered.Wait(WaitLimit, TestContext.Current.CancellationToken));
            Assert.False(stop.IsCompleted);
        }
        finally
        {
            release.Set();
        }
        var error = await Assert.ThrowsAsync<AggregateException>(() =>
            stop.WaitAsync(WaitLimit, TestContext.Current.CancellationToken)
        );
        Assert.Equal(2, error.InnerExceptions.Count);
        Assert.Contains(callbackFailure, error.InnerExceptions);
        Assert.Contains(finalFailure, error.InnerExceptions);
        Assert.False(thread.IsAlive);
        Assert.False(hub.Post(() => { }));
    }

    [Fact]
    public void should_exit_a_dedicated_hub_with_a_self_rescheduling_timer()
    {
        var hub = new Hub(() => 0);
        var count = 0;
        void Repeat()
        {
            if (++count < 100)
                hub.Schedule(0, Repeat);
        }
        hub.Schedule(0, Repeat);
        hub.Post(hub.Stop);
        var thread = hub.Start();
        Assert.True(thread.Join(WaitLimit));
        Assert.Equal(1, count);
    }

    [Theory]
    [InlineData("post")]
    [InlineData("timer")]
    [InlineData("flush")]
    public async Task should_report_a_dedicated_failure_and_continue_peer_work(string source)
    {
        var hub = new Hub();
        var failure = new ApplicationException(source);
        var turns = new List<string>();
        void Fail()
        {
            turns.Add("failed");
            throw failure;
        }
        if (source == "post")
            hub.Post(Fail);
        else if (source == "timer")
        {
            hub.Post(() => { });
            hub.Schedule(0, Fail);
        }
        else
            hub.Post(() =>
            {
                hub.HandleWrite(new ScheduledTransport("flush", turns) { OnFlush = Fail });
                hub.HandleWrite(new ScheduledTransport("second", turns));
            });
        hub.Post(() => turns.Add("peer"));
        var thread = hub.Start();
        var error = await Assert.ThrowsAsync<ApplicationException>(() =>
            hub.StopAsync(() => turns.Add("final"))
                .WaitAsync(WaitLimit, TestContext.Current.CancellationToken)
        );
        Assert.Same(failure, error);
        Assert.False(thread.IsAlive);
        if (source == "flush")
            Assert.Equal(["flush", "failed", "second", "peer", "final"], turns);
        else
            Assert.Equal(["failed", "peer", "final"], turns);
    }

    [Fact]
    public void should_run_every_accepted_post_before_stopping()
    {
        for (var round = 0; round < 500; round++)
        {
            var hub = new Hub();
            var thread = hub.Start();
            var ranCount = 0;
            var acceptedCount = 0;
            var poster = new Thread(() =>
            {
                while (hub.Post(() => ranCount++))
                    acceptedCount++;
            });
            poster.Start();
            hub.Stop();
            Assert.True(poster.Join(WaitLimit));
            Assert.True(thread.Join(WaitLimit));
            Assert.Equal(acceptedCount, ranCount);
        }
    }

    [Fact]
    public void should_stop_while_a_task_keeps_posting()
    {
        var hub = new Hub();
        var thread = hub.Start();
        void Repeat() => hub.Post(Repeat);
        hub.Post(Repeat);
        hub.Stop();
        Assert.True(thread.Join(WaitLimit));
    }

    [Fact]
    public void should_accept_only_cleanup_while_stopping()
    {
        var hub = new Hub();
        var names = new List<string>();
        Assert.True(hub.TryPost(() => names.Add("operation")));
        hub.StopToken.Register(() =>
        {
            Assert.False(hub.TryPost(() => names.Add("late operation")));
            Assert.True(hub.Post(() => names.Add("cleanup")));
        });

        hub.Stop();
        hub.RunReadyWork();

        Assert.Equal(["operation", "cleanup"], names);
        Assert.False(hub.Post(() => names.Add("too late")));
        Assert.False(hub.RunReadyWork());
    }

    [Fact]
    public void should_stop_a_manual_hub_without_another_turn()
    {
        var hub = new Hub();
        var names = new List<string>();
        hub.Post(() => names.Add("discarded"));

        var stop = hub.StopAsync(() => names.Add("final"));

        Assert.True(stop.IsCompletedSuccessfully);
        hub.RunReadyWork();
        Assert.Equal(["final"], names);
        Assert.False(hub.Post(() => { }));
        Assert.True(hub.StopAsync(() => { }).IsFaulted);
    }

    [Fact]
    public void should_stop_from_a_task_and_report_its_failure()
    {
        var hub = new Hub();
        Task? stop = null;
        var count = 0;
        hub.Post(() => stop = hub.StopAsync(() => throw new ApplicationException()));
        hub.Post(() => count++);

        hub.RunReadyWork();

        Assert.IsType<ApplicationException>(stop!.Exception!.InnerException);
        Assert.Equal(0, count);
        Assert.False(hub.Post(() => { }));
    }

    [Fact]
    public async Task should_acknowledge_the_final_action_of_a_dedicated_hub()
    {
        var hub = new Hub();
        var thread = hub.Start();
        var isOwner = false;

        await hub.StopAsync(() => isOwner = hub.IsCurrent)
            .WaitAsync(WaitLimit, TestContext.Current.CancellationToken);

        Assert.True(isOwner);
        Assert.True(thread.Join(WaitLimit));
        await Assert.ThrowsAsync<InvalidOperationException>(() => hub.StopAsync(() => { }));
    }

    [Fact]
    public async Task should_run_the_final_action_after_a_stop_callback_fails()
    {
        var hub = new Hub();
        var hasRun = false;
        hub.StopToken.Register(() => throw new ApplicationException());

        await Assert.ThrowsAsync<AggregateException>(() => hub.StopAsync(() => hasRun = true));

        Assert.True(hasRun);
        Assert.False(hub.Post(() => { }));
    }

    [Theory]
    [InlineData(false)]
    [InlineData(true)]
    public async Task should_run_every_posted_cleanup_after_the_final_action(bool isDedicated)
    {
        var hub = new Hub();
        var names = new List<string>();
        var finalFailure = new ApplicationException("final");
        var nestedFailure = new ApplicationException("nested");
        var cleanupFailure = new ApplicationException("cleanup");
        using var release = new ManualResetEventSlim();
        using var entered = new ManualResetEventSlim();
        if (isDedicated)
            hub.Start();
        var stop = hub.StopAsync(() =>
        {
            entered.Set();
            if (!isDedicated)
                PostCleanup();
            else
                release.Wait(WaitLimit);
            names.Add("final");
            throw new AggregateException(finalFailure, nestedFailure);
        });
        if (isDedicated)
        {
            Assert.True(entered.Wait(WaitLimit, TestContext.Current.CancellationToken));
            PostCleanup();
            release.Set();
        }

        var error = await Assert.ThrowsAsync<AggregateException>(() =>
            stop.WaitAsync(WaitLimit, TestContext.Current.CancellationToken)
        );

        Assert.Equal([finalFailure, nestedFailure, cleanupFailure], error.InnerExceptions);
        Assert.Equal(["final", "first", "second"], names);
        Assert.False(hub.PostCleanup(() => { }));

        void PostCleanup()
        {
            Assert.True(
                hub.PostCleanup(() =>
                {
                    names.Add("first");
                    Assert.True(hub.StopAsync(() => names.Add("nested")).IsFaulted);
                    hub.Stop();
                    Assert.False(hub.PostCleanup(() => names.Add("too late")));
                    throw cleanupFailure;
                })
            );
            Assert.True(hub.Post(() => names.Add("discarded")));
            Assert.True(hub.PostCleanup(() => names.Add("second")));
        }
    }

    [Fact]
    public void should_run_a_cleanup_once_in_order_before_a_graceful_stop()
    {
        var hub = new Hub();
        var names = new List<string>();
        hub.Post(() => names.Add("task"));
        hub.StopToken.Register(() => hub.PostCleanup(() => names.Add("cleanup")));

        hub.Stop();
        hub.RunReadyWork();

        Assert.Equal(["task", "cleanup"], names);
        Assert.False(hub.RunReadyWork());
    }
}
