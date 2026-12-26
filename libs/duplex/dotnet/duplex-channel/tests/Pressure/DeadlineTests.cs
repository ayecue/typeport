using System.Diagnostics;

namespace Typeport.Duplex.Tests.Pressure;

public class DeadlineTests : DeadlineSetup
{
    [Fact]
    public void should_stop_before_the_next_message_when_a_handler_reaches_the_deadline()
    {
        handlers.OnAdd = _ =>
        {
            timestamp += Stopwatch.Frequency;
            return new ValueTask<long>(5);
        };
        // A notification needs no capacity, so only the check before each message applies.
        transport.Receive(EncodeRequest("next"));
        Assert.Equal(["add"], handlers.Events);
        hub.RunReadyWork();
        Assert.Equal(["add", "next"], handlers.Events);
    }

    [Fact]
    public void should_stop_before_a_request_when_its_capacity_check_reaches_the_deadline()
    {
        driver.OnMeasure = () =>
        {
            driver.OnMeasure = null;
            timestamp += Stopwatch.Frequency;
        };
        transport.Receive(EncodeRequest());
        Assert.Null(driver.OnMeasure);
        Assert.Empty(handlers.Events);
        hub.RunReadyWork();
        Assert.Equal(["add"], handlers.Events);
    }
}
