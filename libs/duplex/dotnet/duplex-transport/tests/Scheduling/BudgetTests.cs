using System.Diagnostics;

namespace Typeport.Duplex.Tests.Scheduling;

public class BudgetTests : HubSetup
{
    [Fact]
    public void should_limit_sustained_posts()
    {
        var count = 0;
        void Repeat()
        {
            count++;
            hub.Post(Repeat);
        }
        hub.Post(Repeat);

        Assert.True(hub.RunReadyWork(5, Unlimited));
        Assert.Equal(5, count);
        Assert.True(hub.RunReadyWork(1, Unlimited));
        Assert.Equal(6, count);
    }

    [Fact]
    public void should_alternate_timers_and_posts_across_turns_of_one_task()
    {
        var names = new List<string>();
        for (var index = 0; index < 2; index++)
        {
            hub.Schedule(0, () => names.Add("timer"));
            hub.Post(() => names.Add("post"));
        }

        while (hub.RunReadyWork(1, Unlimited)) { }

        Assert.Equal(4, names.Count);
        Assert.NotEqual(names[0], names[1]);
        Assert.Equal(names[..2], names[2..]);
    }

    [Fact]
    public void should_stop_at_the_deadline_despite_a_millisecond_boundary()
    {
        var count = 0;
        for (var index = 0; index < 3; index++)
            hub.Post(() =>
            {
                count++;
                now = 1;
                timestamp += Stopwatch.Frequency / 10_000;
            });

        hub.RunReadyWork(100, TimeSpan.FromMilliseconds(0.15));

        Assert.Equal(2, count);
    }

    [Fact]
    public void should_run_with_a_positive_sub_millisecond_budget()
    {
        hub.Post(() => { });
        Assert.True(hub.RunReadyWork(1, TimeSpan.FromTicks(1)));
    }

    [Fact]
    public void should_check_the_turn_deadline_even_with_a_delegated_unit()
    {
        hub.Post(() =>
        {
            hub.Budget.Delegate();
            Assert.False(hub.Budget.IsExhausted());
            timestamp += Stopwatch.Frequency;
            Assert.True(hub.Budget.IsExhausted());
            hub.Budget.EndDelegation();
        });
        Assert.True(hub.RunReadyWork(1, TimeSpan.FromMilliseconds(1)));
    }

    [Fact]
    public void should_ignore_protocol_time_changes_during_dispatch()
    {
        var turns = new List<string>();
        var transport = new ScheduledTransport("transport", turns, 17) { OnWork = () => now++ };
        hub.BeginReceive();
        hub.AddTransportWithWork(transport);
        hub.EndReceive();
        Assert.Equal(["transport:16", "transport:1"], turns);
        Assert.False(hub.RunReadyWork());
    }

    [Fact]
    public void should_continue_after_the_first_dispatch_job_misses_its_deadline()
    {
        var turns = new List<string>();
        var delayed = true;
        var delayedHub = new Hub(() => 0, () => delayed ? timestamp++ * Stopwatch.Frequency : 0);
        delayedHub.BeginReceive();
        delayedHub.AddTransportWithWork(new ScheduledTransport("transport", turns, 1));
        delayedHub.EndReceive();
        Assert.Empty(turns);

        delayed = false;
        Assert.True(delayedHub.RunReadyWork(1, Unlimited));
        Assert.Equal(["transport:1"], turns);
        Assert.False(delayedHub.RunReadyWork());
    }

    [Fact]
    public void should_check_the_deadline_before_the_first_task()
    {
        var clocks = 0;
        var slowHub = new Hub(() => now, () => clocks++ * Stopwatch.Frequency);
        var count = 0;
        slowHub.Post(() => count++);
        slowHub.Post(() => count++);

        Assert.False(slowHub.RunReadyWork(100, TimeSpan.FromTicks(1)));
        Assert.Equal(0, count);
        Assert.True(slowHub.RunReadyWork(1, Unlimited));

        Assert.Equal(1, count);
    }

    [Fact]
    public void should_restore_the_unlimited_turn_after_a_task_throws()
    {
        var count = 0;
        hub.Post(() => throw new ApplicationException());
        hub.Post(() => count++);
        hub.Post(() => count++);

        Assert.Throws<ApplicationException>(() => hub.RunReadyWork(1, Unlimited));
        Assert.True(hub.RunReadyWork());

        Assert.Equal(2, count);
    }

    [Fact]
    public void should_reject_an_empty_budget()
    {
        Assert.Throws<ArgumentOutOfRangeException>(() => hub.RunReadyWork(0, Unlimited));
        Assert.Throws<ArgumentOutOfRangeException>(() => hub.RunReadyWork(1, TimeSpan.Zero));
    }
}
