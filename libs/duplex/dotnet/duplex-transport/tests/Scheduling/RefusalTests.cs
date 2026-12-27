using Typeport.Duplex.TestSupport;
using static Typeport.Duplex.Tests.HubTestLimits;

namespace Typeport.Duplex.Tests.Scheduling;

public class RefusalTests
{
    [Theory]
    [InlineData(SecurityKind.None)]
    [InlineData(SecurityKind.Passive)]
    [InlineData(SecurityKind.Initiator)]
    public void should_refuse_a_transport_while_a_manual_hub_stops(SecurityKind kind)
    {
        var fixture = new RefusalSetup();
        fixture.hub.Stop();

        fixture.AssertRefusal(
            Record.Exception(() =>
                new Transport(fixture.hub, fixture.driver, RefusalSetup.CreateSecurity(kind))
            )
        );
        Assert.Empty(fixture.driver.SentBatches);

        fixture.hub.RunReadyWork();
        var afterStop = new MemoryDriver();
        fixture.AssertRefusal(
            Record.Exception(() =>
                new Transport(fixture.hub, afterStop, RefusalSetup.CreateSecurity(kind))
            )
        );
        Assert.Empty(afterStop.SentBatches);
    }

    [Theory]
    [InlineData(SecurityKind.Passive, false)]
    [InlineData(SecurityKind.Passive, true)]
    [InlineData(SecurityKind.Initiator, false)]
    [InlineData(SecurityKind.Initiator, true)]
    public void should_refuse_a_transport_whose_security_stops_the_hub(
        SecurityKind kind,
        bool isImmediate
    )
    {
        var fixture = new RefusalSetup();
        var security = RefusalSetup.CreateSecurity(kind)!;
        security.OnCreate = () =>
        {
            if (isImmediate)
                Assert.True(fixture.hub.StopAsync(() => { }).IsCompletedSuccessfully);
            else
                fixture.hub.Stop();
        };

        fixture.AssertRefusal(
            Record.Exception(() => new Transport(fixture.hub, fixture.driver, security))
        );

        fixture.hub.RunReadyWork();
        Assert.Empty(fixture.driver.SentBatches);
    }

    [Theory]
    [InlineData(SecurityKind.None)]
    [InlineData(SecurityKind.Passive)]
    [InlineData(SecurityKind.Initiator)]
    public async Task should_refuse_a_transport_while_a_dedicated_hub_stops(SecurityKind kind)
    {
        var fixture = new RefusalSetup();
        using var release = new ManualResetEventSlim();
        Exception? refusal = null;
        fixture.hub.Post(() => release.Wait(WaitLimit));
        fixture.hub.Post(() =>
            refusal = Record.Exception(() =>
                new Transport(fixture.hub, fixture.driver, RefusalSetup.CreateSecurity(kind))
            )
        );
        fixture.hub.Start();

        var stop = fixture.hub.StopAsync(() => { });
        release.Set();

        await stop.WaitAsync(WaitLimit, TestContext.Current.CancellationToken);
        fixture.AssertRefusal(refusal);
        Assert.Empty(fixture.driver.SentBatches);
    }

    [Theory]
    [InlineData(SecurityKind.None)]
    [InlineData(SecurityKind.Passive)]
    [InlineData(SecurityKind.Initiator)]
    public void should_release_the_owner_after_a_refusal(SecurityKind kind)
    {
        var fixture = new RefusalSetup();
        fixture.hub.Stop();
        fixture.AssertRefusal(
            Record.Exception(() =>
                new Transport(fixture.hub, fixture.driver, RefusalSetup.CreateSecurity(kind))
            )
        );

        var thread = fixture.hub.Start();

        Assert.True(thread.Join(WaitLimit));
    }

    [Fact]
    public void should_pass_on_a_security_failure_after_a_stop()
    {
        var fixture = new RefusalSetup();
        var failure = new InvalidOperationException("security");
        var security = new RecordSecurity
        {
            OnCreate = () =>
            {
                fixture.hub.Stop();
                throw failure;
            },
        };

        Assert.Same(
            failure,
            Record.Exception(() => new Transport(fixture.hub, fixture.driver, security))
        );
    }
}
