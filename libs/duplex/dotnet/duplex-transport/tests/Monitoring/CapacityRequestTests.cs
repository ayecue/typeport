namespace Typeport.Duplex.Tests.Monitoring;

public class CapacityRequestTests
{
    [Fact]
    public void should_count_the_next_request_after_a_writer_has_nothing_left_to_write()
    {
        var fixture = new CapacityRequestSetup();
        fixture.transport.Writer.WaitForCapacity(() => { });
        fixture.AssertRequests(1, isWaiting: true);

        fixture.transport.ResumeWrites();
        fixture.AssertRequests(1, isWaiting: false);
        fixture.transport.Writer.WaitForCapacity(() => { });

        fixture.AssertRequests(2, isWaiting: true);
    }

    [Fact]
    public void should_continue_a_request_until_no_writer_waits()
    {
        var fixture = new CapacityRequestSetup();
        var isSuperseded = false;
        void WaitAgain()
        {
            if (!isSuperseded)
                fixture.transport.Writer.WaitForCapacity(WaitAgain);
        }
        fixture.transport.Writer.WaitForCapacity(() => { });
        fixture.transport.Writer.WaitForCapacity(WaitAgain);

        for (var wakeup = 0; wakeup < 3; wakeup++)
        {
            fixture.transport.ResumeWrites();
            fixture.AssertRequests(1, isWaiting: true);
        }
        isSuperseded = true;
        fixture.transport.ResumeWrites();
        fixture.AssertRequests(1, isWaiting: false);
        fixture.transport.Writer.WaitForCapacity(() => { });

        fixture.AssertRequests(2, isWaiting: true);
    }

    [Fact]
    public void should_count_the_next_request_after_a_writer_fails()
    {
        var fixture = new CapacityRequestSetup();
        fixture.transport.Writer.WaitForCapacity(() => throw new ApplicationException());

        Assert.Throws<ApplicationException>(fixture.transport.ResumeWrites);
        fixture.AssertRequests(1, isWaiting: false);
        fixture.transport.Writer.WaitForCapacity(() => { });

        fixture.AssertRequests(2, isWaiting: true);
    }

    [Fact]
    public void should_continue_a_request_while_writers_take_turns()
    {
        var fixture = new CapacityRequestSetup();
        var turns = new List<string>();
        fixture.ScheduleWrites("first", 2, turns);
        fixture.ScheduleWrites("second", 2, turns);
        fixture.AssertRequests(1, isWaiting: true);

        fixture.driver.QueuedBytes = 0;
        fixture.transport.ResumeWrites();
        // The second round has capacity, so it runs without another notification.
        Assert.Equal(["first", "second"], turns);
        fixture.AssertRequests(1, isWaiting: true);
        fixture.hub.RunReadyWork();

        Assert.Equal(["first", "second", "first", "second"], turns);
        Assert.Equal(1, fixture.driver.NotificationRequests);
        fixture.AssertRequests(1, isWaiting: false);
        fixture.driver.QueuedBytes = CapacityRequestSetup.FullQueue;
        fixture.transport.Writer.WaitForCapacity(() => { });
        fixture.AssertRequests(2, isWaiting: true);
    }
}
