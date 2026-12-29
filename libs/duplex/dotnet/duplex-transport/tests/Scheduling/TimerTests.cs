namespace Typeport.Duplex.Tests.Scheduling;

public class TimerTests
{
    [Fact]
    public void should_run_due_timers_between_tasks()
    {
        long now = 0;
        var hub = new Hub(() => now);
        var timerTimes = new List<long>();
        var remainingTasks = 100;
        void RunTask()
        {
            now++;
            if (--remainingTasks > 0)
            {
                hub.Post(RunTask);
            }
        }

        hub.Schedule(10, () => timerTimes.Add(now));
        hub.Schedule(20, () => timerTimes.Add(now));
        hub.Post(RunTask);
        hub.RunReadyWork();

        Assert.Equal([10, 20], timerTimes);
    }

    [Fact]
    public void should_run_tasks_and_other_timers_while_an_interval_is_overdue()
    {
        long now = 0;
        var hub = new Hub(() => now);
        var events = new List<string>();
        var intervalCount = 0;
        using var interval = hub.ScheduleInterval(
            1,
            () =>
            {
                now += 2;
                if (++intervalCount == 100)
                {
                    throw new InvalidOperationException("overdue interval execution limit reached");
                }
            }
        );

        hub.Schedule(5, () => events.Add("timer"));
        now = 1;
        hub.Post(() => hub.Post(() => events.Add("task")));
        Assert.Throws<InvalidOperationException>(() => hub.RunReadyWork());

        Assert.Equal(["task", "timer"], events);
    }

    [Fact]
    public void should_run_an_interval_once_after_a_delay_of_several_periods()
    {
        long now = 0;
        var hub = new Hub(() => now);
        var runTimes = new List<long>();
        using var interval = hub.ScheduleInterval(10, () => runTimes.Add(now));

        now = 55;
        hub.RunReadyWork();
        now = 64;
        hub.RunReadyWork();
        now = 65;
        hub.RunReadyWork();

        Assert.Equal([55, 65], runTimes);
    }
}
