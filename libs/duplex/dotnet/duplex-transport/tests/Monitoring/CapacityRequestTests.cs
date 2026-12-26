namespace Typeport.Duplex.Tests.Monitoring;

public class CapacityRequestTests : CapacityRequestSetup
{
    [Fact]
    public void should_count_the_next_request_after_a_writer_has_nothing_left_to_write()
    {
        transport.Writer.WaitForCapacity(() => { });
        AssertRequests(1, isWaiting: true);

        transport.ResumeWrites();
        AssertRequests(1, isWaiting: false);
        transport.Writer.WaitForCapacity(() => { });

        AssertRequests(2, isWaiting: true);
    }

    [Fact]
    public void should_continue_a_request_until_no_writer_waits()
    {
        var isSuperseded = false;
        void WaitAgain()
        {
            if (!isSuperseded)
                transport.Writer.WaitForCapacity(WaitAgain);
        }
        transport.Writer.WaitForCapacity(() => { });
        transport.Writer.WaitForCapacity(WaitAgain);

        for (var wakeup = 0; wakeup < 3; wakeup++)
        {
            transport.ResumeWrites();
            AssertRequests(1, isWaiting: true);
        }
        isSuperseded = true;
        transport.ResumeWrites();
        AssertRequests(1, isWaiting: false);
        transport.Writer.WaitForCapacity(() => { });

        AssertRequests(2, isWaiting: true);
    }

    [Fact]
    public void should_count_the_next_request_after_a_writer_fails()
    {
        transport.Writer.WaitForCapacity(() => throw new ApplicationException());

        Assert.Throws<ApplicationException>(transport.ResumeWrites);
        AssertRequests(1, isWaiting: false);
        transport.Writer.WaitForCapacity(() => { });

        AssertRequests(2, isWaiting: true);
    }

    [Fact]
    public void should_continue_a_request_while_writers_take_turns()
    {
        var turns = new List<string>();
        ScheduleWrites("first", 2, turns);
        ScheduleWrites("second", 2, turns);
        AssertRequests(1, isWaiting: true);

        driver.QueuedBytes = 0;
        transport.ResumeWrites();
        // The second round has capacity, so it runs without another notification.
        Assert.Equal(["first", "second"], turns);
        AssertRequests(1, isWaiting: true);
        hub.RunReadyWork();

        Assert.Equal(["first", "second", "first", "second"], turns);
        Assert.Equal(1, driver.NotificationRequests);
        AssertRequests(1, isWaiting: false);
        driver.QueuedBytes = FullQueue;
        transport.Writer.WaitForCapacity(() => { });
        AssertRequests(2, isWaiting: true);
    }
}
