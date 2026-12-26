using Typeport.Duplex.Diagnostics.Network;
using Typeport.Duplex.TestSupport;
using Typeport.Duplex.TestSupport.Calculator.Provider;

namespace Typeport.Duplex.Tests.Driver;

public class ShutdownTests : ShutdownSetup
{
    [Fact]
    public void should_check_shutdown_after_the_timer_submits_the_final_record()
    {
        long now = 0;
        var hub = new Hub(() => now);
        using var owner = Transport.Prepare(hub, driver);
        var channel = new CalculatorChannel(owner.Transport, new CalculatorRouter());
        var shutdowns = 0;
        owner.Transport.OnShutdown += () => shutdowns++;
        owner.Start();
        driver.Receiver.Receive(FixtureSetup.CreateOpenBatch());
        hub.RunReadyWork();
        driver.Records.Clear();
        driver.RecordCapacity = new(0, 100);
        channel.Close();
        hub.RunReadyWork();
        Assert.Empty(driver.Records);
        Assert.Equal(0, shutdowns);

        driver.RecordCapacity = new(100, 100);
        now = 10;
        hub.RunReadyWork();
        Assert.Single(driver.Records);
        Assert.Equal(1, shutdowns);
    }

    [Fact]
    public void should_end_without_binding_a_driver_that_cannot_account_for_protection()
    {
        var hub = new Hub();
        using var owner = Transport.Prepare(
            hub,
            driver,
            MonitorSetup.Options,
            new RecordSecurity()
        );
        var channel = new CalculatorChannel(owner.Transport, new CalculatorRouter());
        owner.Start();
        Assert.Equal(ErrorCode.Insecure, channel.CloseReason);
        Assert.True(owner.Transport.TryGetMetrics(out var metrics));
        Assert.Equal(FailureCategory.Security, metrics.Read().Failure);
        Assert.Equal(0, driver.StartCount);
        Assert.Equal(1, driver.DisposeCount);
    }

    [Fact]
    public void should_report_a_refusal_once_without_retrying_or_counting_a_write_failure()
    {
        var hub = new Hub();
        driver.Result = Submission.Fail(ErrorCode.Overload);
        using var owner = Transport.Prepare(hub, driver, MonitorSetup.Options);
        var channel = new CalculatorChannel(owner.Transport, new CalculatorRouter());
        owner.Start();
        hub.RunReadyWork();
        driver.Receiver.ResumeWrites();
        hub.RunReadyWork();
        Assert.Single(driver.Records);
        Assert.Equal(ErrorCode.Overload, channel.CloseReason);
        Assert.True(owner.Transport.TryGetMetrics(out var metrics));
        Assert.Null(metrics.Read().Failure);
        Assert.Equal(1, driver.DisposeCount);
    }
}
