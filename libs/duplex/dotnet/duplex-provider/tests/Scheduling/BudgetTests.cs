using System.Diagnostics;

namespace Typeport.Duplex.Tests.Scheduling;

public class BudgetTests : BudgetSetup
{
    [Theory]
    [InlineData(1)]
    [InlineData(3)]
    public void should_share_the_task_limit_with_dispatched_messages(int maxTasks)
    {
        transport.Receive(SensorSetup.EncodeSilences(10));
        hub.Post(() => { });

        var turns = 0;
        for (var previous = names.Count; names.Count < 10; previous = names.Count)
        {
            hub.RunReadyWork(maxTasks, TimeSpan.MaxValue);
            Assert.InRange(names.Count - previous, 0, maxTasks);
            Assert.True(++turns < 30);
        }
        Assert.Equal(10, names.Count);
    }

    [Fact]
    public void should_leave_a_received_batch_to_the_next_turn_at_the_deadline()
    {
        hub.Post(() =>
        {
            timestamp += Stopwatch.Frequency;
            transport.Receive(SensorSetup.EncodeSilences(2));
        });

        hub.RunReadyWork(100, TimeSpan.FromMilliseconds(1));
        Assert.Empty(names);
        hub.RunReadyWork(1, TimeSpan.FromMilliseconds(1));
        Assert.Single(names);
        hub.RunReadyWork();
        Assert.Equal(2, names.Count);
    }
}
