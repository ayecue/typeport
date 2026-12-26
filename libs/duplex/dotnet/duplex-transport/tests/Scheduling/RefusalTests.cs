using Typeport.Duplex.TestSupport;
using static Typeport.Duplex.Tests.HubTimeout;

namespace Typeport.Duplex.Tests.Scheduling;

public class RefusalTests : RefusalSetup
{
    [Theory]
    [InlineData(SecurityKind.None)]
    [InlineData(SecurityKind.Passive)]
    [InlineData(SecurityKind.Initiator)]
    public void should_refuse_a_transport_while_a_manual_hub_stops(SecurityKind kind)
    {
        hub.Stop();

        AssertRefusal(Record.Exception(() => new Transport(hub, driver, CreateSecurity(kind))));
        Assert.Empty(driver.SentBatches);

        hub.RunReadyWork();
        var afterStop = new MemoryDriver();
        AssertRefusal(Record.Exception(() => new Transport(hub, afterStop, CreateSecurity(kind))));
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
        var security = CreateSecurity(kind)!;
        security.OnCreate = () =>
        {
            if (isImmediate)
                Assert.True(hub.StopAsync(() => { }).IsCompletedSuccessfully);
            else
                hub.Stop();
        };

        AssertRefusal(Record.Exception(() => new Transport(hub, driver, security)));

        hub.RunReadyWork();
        Assert.Empty(driver.SentBatches);
    }

    [Theory]
    [InlineData(SecurityKind.None)]
    [InlineData(SecurityKind.Passive)]
    [InlineData(SecurityKind.Initiator)]
    public async Task should_refuse_a_transport_while_a_dedicated_hub_stops(SecurityKind kind)
    {
        using var release = new ManualResetEventSlim();
        Exception? refusal = null;
        hub.Post(() => release.Wait(WaitLimit));
        hub.Post(() =>
            refusal = Record.Exception(() => new Transport(hub, driver, CreateSecurity(kind)))
        );
        hub.Start();

        var stop = hub.StopAsync(() => { });
        release.Set();

        await stop.WaitAsync(WaitLimit, TestContext.Current.CancellationToken);
        AssertRefusal(refusal);
        Assert.Empty(driver.SentBatches);
    }

    [Theory]
    [InlineData(SecurityKind.None)]
    [InlineData(SecurityKind.Passive)]
    [InlineData(SecurityKind.Initiator)]
    public void should_release_the_owner_after_a_refusal(SecurityKind kind)
    {
        hub.Stop();
        AssertRefusal(Record.Exception(() => new Transport(hub, driver, CreateSecurity(kind))));

        var thread = hub.Start();

        Assert.True(thread.Join(WaitLimit));
    }

    [Fact]
    public void should_pass_on_a_security_failure_after_a_stop()
    {
        var failure = new InvalidOperationException("security");
        var security = new RecordSecurity
        {
            OnCreate = () =>
            {
                hub.Stop();
                throw failure;
            },
        };

        Assert.Same(failure, Record.Exception(() => new Transport(hub, driver, security)));
    }
}
