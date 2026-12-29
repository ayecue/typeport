using System.Diagnostics;

namespace Typeport.Duplex.Tests.Pressure;

public class DeadlineTests
{
    [Fact]
    public void should_stop_before_the_next_message_when_a_handler_reaches_the_deadline()
    {
        var fixture = new DeadlineSetup();
        fixture.handlers.OnAdd = _ =>
        {
            fixture.timestamp += Stopwatch.Frequency;
            return new ValueTask<long>(5);
        };
        // A notification needs no capacity, so only the check before each message applies.
        fixture.transport.Receive(DeadlineSetup.EncodeRequest("next"));
        Assert.Equal(["add"], fixture.handlers.Events);
        fixture.hub.RunReadyWork();
        Assert.Equal(["add", "next"], fixture.handlers.Events);
    }

    [Fact]
    public void should_stop_before_a_request_when_its_capacity_check_reaches_the_deadline()
    {
        var fixture = new DeadlineSetup();
        fixture.driver.OnMeasure = () =>
        {
            fixture.driver.OnMeasure = null;
            fixture.timestamp += Stopwatch.Frequency;
        };
        fixture.transport.Receive(DeadlineSetup.EncodeRequest());
        Assert.Null(fixture.driver.OnMeasure);
        Assert.Empty(fixture.handlers.Events);
        fixture.hub.RunReadyWork();
        Assert.Equal(["add"], fixture.handlers.Events);
    }
}
