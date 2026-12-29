using System.Diagnostics;

namespace Typeport.Duplex.Tests.Scheduling;

public class BudgetTests
{
    [Theory]
    [InlineData(1)]
    [InlineData(3)]
    public void should_share_the_task_limit_with_dispatched_messages(int maxTasks)
    {
        var fixture = new BudgetSetup();
        fixture.transport.Receive(SensorSetup.EncodeSilences(10));
        fixture.hub.Post(() => { });

        var turns = 0;
        for (
            var previous = fixture.names.Count;
            fixture.names.Count < 10;
            previous = fixture.names.Count
        )
        {
            fixture.hub.RunReadyWork(maxTasks, TimeSpan.MaxValue);
            Assert.InRange(fixture.names.Count - previous, 0, maxTasks);
            Assert.True(++turns < 30);
        }
        Assert.Equal(10, fixture.names.Count);
    }

    [Fact]
    public void should_leave_a_received_batch_to_the_next_turn_at_the_deadline()
    {
        var fixture = new BudgetSetup();
        fixture.hub.Post(() =>
        {
            fixture.timestamp += Stopwatch.Frequency;
            fixture.transport.Receive(SensorSetup.EncodeSilences(2));
        });

        fixture.hub.RunReadyWork(100, TimeSpan.FromMilliseconds(1));
        Assert.Empty(fixture.names);
        fixture.hub.RunReadyWork(1, TimeSpan.FromMilliseconds(1));
        Assert.Single(fixture.names);
        fixture.hub.RunReadyWork();
        Assert.Equal(2, fixture.names.Count);
    }
}
