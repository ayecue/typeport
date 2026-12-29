namespace Typeport.Duplex.Tests.Pressure;

public class ShutdownTests
{
    [Fact]
    public void should_report_shutdown_after_the_final_close_reaches_the_driver()
    {
        var fixture = new ShutdownSetup();
        fixture.channel.Close();
        fixture.hub.RunReadyWork();
        Assert.Equal(["close", "shutdown after 1"], fixture.names);
    }

    [Fact]
    public void should_report_shutdown_when_the_last_cleanup_cannot_post()
    {
        var fixture = new ShutdownSetup();
        fixture.hub.Post(() => Assert.True(fixture.hub.Post(() => fixture.channel.Close())));
        fixture.hub.Stop();
        fixture.hub.RunReadyWork();
        Assert.Equal(["close", "shutdown after 1"], fixture.names);
    }

    [Fact]
    public void should_delay_shutdown_until_a_notification_restores_capacity()
    {
        var fixture = new ShutdownSetup();
        fixture.driver.QueuedBytes = ShutdownSetup.FullBytes;
        fixture.channel.Close();
        fixture.hub.RunReadyWork();
        Assert.DoesNotContain(fixture.names, name => name.StartsWith("shutdown"));

        fixture.driver.QueuedBytes = 0;
        fixture.hub.Post(fixture.transport.ResumeWrites);
        fixture.hub.RunReadyWork();
        Assert.Equal("shutdown after 1", fixture.names[^1]);
        Assert.Single(fixture.driver.SentBatches);
    }

    [Fact]
    public void should_report_a_disconnect_once()
    {
        var fixture = new ShutdownSetup();
        fixture.transport.Disconnect();
        fixture.transport.Disconnect();
        fixture.transport.ResumeWrites();
        fixture.hub.RunReadyWork();
        Assert.Equal(["close", "shutdown after 0"], fixture.names);
    }
}
