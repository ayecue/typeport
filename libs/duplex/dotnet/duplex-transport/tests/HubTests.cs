using System.Diagnostics;

namespace Typeport.Duplex.Tests;

public class HubTests
{
    [Fact]
    public void should_rotate_transports_after_the_outer_receive()
    {
        var hub = new Hub(() => 41, () => 0);
        var turns = new List<string>();
        var first = new ScheduledTransport("first", turns, 17);
        var second = new ScheduledTransport("second", turns, 1);
        hub.BeginReceive();
        hub.BeginReceive();
        hub.AddTransportWithWork(first);
        hub.AddTransportWithWork(second);
        hub.EndReceive();
        Assert.Empty(turns);

        hub.EndReceive();
        Assert.Equal(["first:16", "second:1", "first:1"], turns);
        Assert.False(hub.RunReadyWork());
    }

    [Fact]
    public void should_rotate_after_a_nested_receive_and_a_yield()
    {
        long timestamp = 0;
        var hub = new Hub(() => 0, () => timestamp);
        var turns = new List<string>();
        var first = new ScheduledTransport("first", turns, 17);
        var second = new ScheduledTransport("second", turns, 1);
        var third = new ScheduledTransport("third", turns, 1);
        first.OnWork = () =>
        {
            first.OnWork = null;
            hub.BeginReceive();
            hub.AddTransportWithWork(third);
            hub.EndReceive();
            timestamp += Stopwatch.Frequency / 1000;
        };
        hub.BeginReceive();
        hub.AddTransportWithWork(first);
        hub.AddTransportWithWork(second);
        hub.EndReceive();
        Assert.Equal(["first:16"], turns);

        hub.RunReadyWork();
        Assert.Equal(["first:16", "second:1", "third:1", "first:1"], turns);
        Assert.False(hub.RunReadyWork());
    }

    [Fact]
    public void should_flush_each_transport_once_in_order_of_first_write()
    {
        var hub = new Hub(() => 0);
        var turns = new List<string>();
        var first = new ScheduledTransport("first", turns);
        var second = new ScheduledTransport("second", turns);
        var third = new ScheduledTransport("third", turns);
        hub.HandleWrite(first);
        hub.HandleWrite(second);
        hub.HandleWrite(third);
        hub.HandleWrite(second);
        hub.HandleWrite(first);

        hub.RunReadyWork();
        Assert.Equal(["first", "second", "third"], turns);
    }

    [Fact]
    public void should_preserve_a_write_to_a_later_transport_during_flush()
    {
        var hub = new Hub(() => 0);
        var turns = new List<string>();
        var first = new ScheduledTransport("first", turns);
        var second = new ScheduledTransport("second", turns);
        first.OnFlush = () =>
        {
            first.OnFlush = null;
            hub.HandleWrite(second);
            first.RequiresFlush = true;
        };
        second.OnFlush = () => first.RequiresFlush = false;
        hub.HandleWrite(first);
        hub.HandleWrite(second);

        hub.RunReadyWork();
        Assert.Equal(["first", "second", "second", "first"], turns);
        Assert.False(hub.RunReadyWork());
    }

    [Fact]
    public void should_snapshot_and_deduplicate_flushes()
    {
        var hub = new Hub(() => 0);
        var turns = new List<string>();
        var first = new ScheduledTransport("first", turns);
        var second = new ScheduledTransport("second", turns);
        first.OnFlush = () =>
        {
            hub.HandleWrite(second);
            hub.Post(() => turns.Add("posted"));
        };
        hub.HandleWrite(first);
        hub.HandleWrite(first);

        hub.RunReadyWork();
        Assert.Equal(["first", "posted", "second"], turns);
    }

    [Fact]
    public void should_preserve_timer_fairness()
    {
        var hub = new Hub(() => 0);
        var turns = new List<string>();
        void PostAgain()
        {
            turns.Add("post");
            if (turns.Count < 8)
                hub.Post(PostAgain);
        }
        void ScheduleAgain()
        {
            turns.Add("timer");
            if (turns.Count < 8)
                hub.Schedule(0, ScheduleAgain);
        }

        hub.Post(PostAgain);
        hub.Schedule(0, ScheduleAgain);
        hub.RunReadyWork();
        Assert.Equal(
            ["post", "timer", "post", "timer", "post", "timer", "post", "timer", "post"],
            turns
        );
    }

    [Fact]
    public void should_release_monitor_before_callback()
    {
        var hub = new Hub(() => 0);
        var ran = false;
        hub.Schedule(
            0,
            () =>
            {
                var producer = new Thread(() => hub.Post(() => ran = true));
                producer.Start();
                Assert.True(producer.Join(TimeSpan.FromSeconds(5)));
            }
        );
        hub.RunReadyWork();
        Assert.True(ran);
    }

    [Fact]
    public void should_wake_for_concurrent_posts_and_stop()
    {
        var hub = new Hub();
        using var release = new ManualResetEventSlim();
        hub.Post(() => release.Wait(TimeSpan.FromSeconds(5)));
        var runner = hub.Start();
        var count = 0;
        try
        {
            Parallel.For(0, 100, _ => hub.Post(() => count++));
        }
        finally
        {
            hub.Stop();
            release.Set();
        }
        Assert.True(runner.Join(TimeSpan.FromSeconds(5)));
        Assert.Equal(100, count);
    }

    [Fact]
    public void should_recalculate_the_deadline_after_cancellation()
    {
        long now = 0;
        var hub = new Hub(() => now);
        var first = hub.Schedule(10, () => Assert.Fail("cancelled timer ran"));
        var fired = false;
        hub.Schedule(20, () => fired = true);
        first.Dispose();
        now = 10;
        Assert.False(hub.RunReadyWork());
        now = 20;
        Assert.True(hub.RunReadyWork());
        Assert.True(fired);
    }
}
