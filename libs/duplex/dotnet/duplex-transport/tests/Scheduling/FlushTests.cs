using System.Diagnostics;

namespace Typeport.Duplex.Tests.Scheduling;

public class FlushTests : HubSetup
{
    [Fact]
    public void should_charge_each_flush_and_resume_before_the_next_post()
    {
        var turns = new List<string>();
        var first = new ScheduledTransport("first", turns);
        var second = new ScheduledTransport("second", turns);
        first.OnFlush = () =>
        {
            first.OnFlush = null;
            hub.HandleWrite(second);
            hub.HandleWrite(second);
            first.RequiresFlush = true;
        };
        second.OnFlush = () => first.RequiresFlush = false;
        hub.Post(() =>
        {
            turns.Add("post");
            hub.HandleWrite(first);
            hub.HandleWrite(second);
        });
        hub.Post(() => turns.Add("peer"));

        string[] expected = ["post", "first", "second", "peer", "second", "first"];
        for (var index = 0; index < expected.Length; index++)
        {
            Assert.True(hub.RunReadyWork(1, TimeSpan.MaxValue));
            Assert.Equal(expected[..(index + 1)], turns);
        }
        Assert.False(hub.RunReadyWork());
    }

    [Fact]
    public void should_preserve_a_second_flush_requested_before_the_first_turn_resumes()
    {
        var turns = new List<string>();
        var first = new ScheduledTransport("first", turns);
        var second = new ScheduledTransport("second", turns);
        hub.Post(() => hub.HandleWrite(first));
        Assert.True(hub.RunReadyWork(1, TimeSpan.MaxValue));
        Assert.Empty(turns);

        hub.HandleWrite(first);
        hub.HandleWrite(second);
        hub.HandleWrite(first);
        hub.Post(() => turns.Add("post"));

        Assert.True(hub.RunReadyWork());
        Assert.Equal(["first", "post", "first", "second"], turns);
        Assert.False(hub.RunReadyWork());
    }

    [Fact]
    public void should_check_the_deadline_before_every_flush()
    {
        var turns = new List<string>();
        var first = new ScheduledTransport("first", turns)
        {
            OnFlush = () => timestamp += Stopwatch.Frequency,
        };
        var second = new ScheduledTransport("second", turns);
        hub.HandleWrite(first);
        hub.HandleWrite(second);
        hub.Schedule(0, () => timestamp += Stopwatch.Frequency);

        Assert.True(hub.RunReadyWork(5, TimeSpan.FromMilliseconds(1)));
        Assert.Empty(turns);
        Assert.True(hub.RunReadyWork(5, TimeSpan.FromMilliseconds(1)));
        Assert.Equal(["first"], turns);
        Assert.True(hub.RunReadyWork(1, TimeSpan.MaxValue));
        Assert.Equal(["first", "second"], turns);
    }

    [Fact]
    public void should_resume_peer_flushes_after_a_manual_failure()
    {
        var turns = new List<string>();
        var failure = new ApplicationException();
        hub.HandleWrite(new ScheduledTransport("first", turns) { OnFlush = () => throw failure });
        hub.HandleWrite(new ScheduledTransport("second", turns));
        Assert.Same(failure, Assert.Throws<ApplicationException>(() => hub.RunReadyWork()));
        Assert.True(hub.RunReadyWork());
        Assert.Equal(["first", "second"], turns);
    }

    [Fact]
    public void should_limit_rescheduling_after_repeated_flush_failures()
    {
        var turns = new List<string>();
        var error = new ApplicationException();
        var first = new ScheduledTransport("first", turns)
        {
            RequiresFlush = true,
            OnFlush = () => throw error,
        };
        var second = new ScheduledTransport("second", turns);
        hub.HandleWrite(first);
        hub.HandleWrite(second);
        Assert.Same(error, Record.Exception(() => hub.RunReadyWork()));
        Assert.True(first.HasFlushRequest);
        Assert.Same(error, Record.Exception(() => hub.RunReadyWork()));
        Assert.False(first.HasFlushRequest);
        Assert.False(hub.RunReadyWork());
        Assert.Equal(["first", "second", "first"], turns);
    }

    [Fact]
    public void should_preserve_a_flush_error_if_the_idle_check_also_throws()
    {
        var turns = new List<string>();
        var error = new ApplicationException();
        var transport = new ScheduledTransport("first", turns)
        {
            OnFlush = () => throw error,
            OnIdle = () => throw new InvalidOperationException(),
        };
        hub.HandleWrite(transport);
        Assert.Same(error, Record.Exception(() => hub.RunReadyWork()));
        Assert.True(transport.HasFlushRequest);
        transport.OnFlush = null;
        transport.OnIdle = null;
        Assert.True(hub.RunReadyWork());
        Assert.False(transport.HasFlushRequest);
        Assert.False(hub.RunReadyWork());
    }
}
