namespace Typeport.Duplex.Tests.Pressure;

public class ShutdownTests : ShutdownSetup
{
    [Fact]
    public void should_report_shutdown_after_the_final_close_reaches_the_driver()
    {
        channel.Close();
        hub.RunReadyWork();
        Assert.Equal(["close", "shutdown after 1"], names);
    }

    [Fact]
    public void should_report_shutdown_when_the_last_cleanup_cannot_post()
    {
        hub.Post(() => Assert.True(hub.Post(() => channel.Close())));
        hub.Stop();
        hub.RunReadyWork();
        Assert.Equal(["close", "shutdown after 1"], names);
    }

    [Fact]
    public void should_delay_shutdown_until_a_notification_restores_capacity()
    {
        driver.QueuedBytes = FullBytes;
        channel.Close();
        hub.RunReadyWork();
        Assert.DoesNotContain(names, name => name.StartsWith("shutdown"));

        driver.QueuedBytes = 0;
        hub.Post(transport.ResumeWrites);
        hub.RunReadyWork();
        Assert.Equal("shutdown after 1", names[^1]);
        Assert.Single(driver.SentBatches);
    }

    [Fact]
    public void should_report_a_disconnect_once()
    {
        transport.Disconnect();
        transport.Disconnect();
        transport.ResumeWrites();
        hub.RunReadyWork();
        Assert.Equal(["close", "shutdown after 0"], names);
    }
}
