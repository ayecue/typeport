using Typeport.Duplex.Internal.Network;
using Typeport.Duplex.TestSupport;

namespace Typeport.Duplex.Tests.Pressure;

public class ReadPressureTests
{
    [Theory]
    [InlineData(4096, 1024, new string[0])]
    [InlineData(4097, 1024, new[] { "pause" })]
    [InlineData(4097, 1023, new[] { "pause", "resume" })]
    public void should_pause_above_and_resume_below_the_limits(
        int queuedCount,
        int remainingCount,
        string[] events
    )
    {
        var driver = new ControlledDriver();
        var pressure = new ReadPressure(driver);
        for (var count = 1; count <= queuedCount; count++)
            pressure.HandleEnqueue(count);
        for (var count = queuedCount - 1; count >= remainingCount; count--)
            pressure.HandleDispatch(count);
        Assert.Equal(events, driver.Events);
    }
}
