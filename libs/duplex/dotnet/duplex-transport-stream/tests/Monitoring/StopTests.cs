using Typeport.Duplex.Diagnostics.Network;
using Typeport.Duplex.IO.Stream.Tests.Support;
using Typeport.Duplex.IO.Stream.Tests.Support.Monitoring;
using Typeport.Duplex.IO.Stream.Tests.Support.Streams;
using Typeport.Duplex.TestSupport;
using Typeport.Duplex.TestSupport.Calculator.Provider;
using static Typeport.Duplex.IO.Stream.Tests.Support.Monitoring.StopSetup;
using static Typeport.Duplex.IO.Stream.Tests.Support.StreamSetup;

namespace Typeport.Duplex.IO.Stream.Tests.Monitoring;

using Client = Typeport.Duplex.TestSupport.Calculator.Client;

public class StopTests
{
    [Theory]
    [InlineData(EndKind.None)]
    [InlineData(EndKind.Disposal)]
    [InlineData(EndKind.Abort)]
    public void should_publish_the_final_sample_of_a_manual_hub(EndKind kind)
    {
        var hub = new Hub();
        var driver = CreateDriver(hub, new SuppliedStream([]));
        driver.Start();
        // A queued disconnect must survive a stop that discards ordinary posts.
        if (kind == EndKind.Disposal)
            driver.Dispose();
        else if (kind == EndKind.Abort)
            RunElsewhere(driver.Abort);
        Assert.Null(driver.Transport.EndReason);

        Assert.True(hub.StopAsync(() => { }).IsCompletedSuccessfully);

        AssertEnd(driver, null);
    }

    [Fact]
    public void should_retain_the_first_cause_of_a_posted_disconnect()
    {
        var hub = new Hub();
        var stream = new FailingStream(StreamOperation.Read);
        var driver = CreateDriver(hub, stream);
        driver.Start();
        // The stream closes after the failure is recorded, while its disconnect waits for the hub.
        Assert.True(SpinWait.SpinUntil(() => !stream.CanRead, WaitLimit));
        Assert.Null(driver.Transport.EndReason);

        Assert.True(hub.StopAsync(() => { }).IsCompletedSuccessfully);

        AssertEnd(driver, FailureCategory.Read);
    }

    [Fact]
    public void should_retain_the_gauges_from_before_the_end()
    {
        var hub = new Hub();
        var driver = CreateDriver(hub, new SuppliedStream([]));
        var channel = new CalculatorChannel(driver.Transport, new FixtureSetup.Logger([]));
        driver.Start();
        TransportGauges? gauges = null;

        var stop = hub.StopAsync(() => gauges = ReadMetrics(driver).Gauges);

        Assert.True(stop.IsCompletedSuccessfully);
        Assert.Equal(1, gauges!.Value.AttachedChannels);
        Assert.Equal(gauges, ReadMetrics(driver).Gauges);
        Assert.Equal(ErrorCode.ConnectionLoss, channel.CloseReason);
        AssertEnd(driver, null);
    }

    [Fact]
    public async Task should_end_every_driver_and_report_the_callback_failures()
    {
        var hub = new Hub();
        var finalFailure = new ApplicationException("final");
        var shutdownFailure = new ApplicationException("shutdown");
        var first = CreateDriver(hub, new SuppliedStream([]));
        var second = CreateDriver(hub, new SuppliedStream([]));
        first.Start();
        second.Start();
        first.Transport.OnShutdown += () => throw shutdownFailure;
        second.Transport.OnShutdown += () => throw shutdownFailure;

        var error = await Assert.ThrowsAsync<AggregateException>(() =>
            hub.StopAsync(() => throw finalFailure)
        );

        Assert.Equal([finalFailure, shutdownFailure, shutdownFailure], error.InnerExceptions);
        AssertEnd(first, null);
        AssertEnd(second, null);
    }

    [Theory]
    [InlineData(false)]
    [InlineData(true)]
    public async Task should_close_open_calls_before_the_disconnect(bool isDisposed)
    {
        var hub = new Hub();
        var driver = CreateDriver(hub, new SuppliedStream([]));
        var user = new Client.UserChannel(driver.Transport, new Client.UserRouter());
        driver.Start();
        var events = new List<string>();
        user.OnClose += reason => events.Add($"channel {reason}");
        driver.Transport.OnShutdown += () => events.Add("shutdown");
        var call = user.AddAsync(new Client.Add(1, 2), TestContext.Current.CancellationToken);
        if (isDisposed)
            driver.Dispose();

        Assert.True(hub.StopAsync(() => events.Add("final")).IsCompletedSuccessfully);

        var error = await Assert.ThrowsAsync<ChannelException>(() => call);
        Assert.Equal(ErrorCode.ClosedChannel, error.Code);
        Assert.Equal(["final", "channel ConnectionLoss", "shutdown"], events);
        AssertEnd(driver, null);
    }

    /// <summary>The clock runs under the mailbox's lock, which stalls the other thread just before it posts.</summary>
    [Theory]
    [InlineData(false)]
    [InlineData(true)]
    public void should_end_a_driver_whose_disconnect_another_thread_has_not_posted(bool isAborted)
    {
        Action? onClock = null;
        var stoppedHub = new Hub(() =>
        {
            var callback = onClock;
            onClock = null;
            callback?.Invoke();
            return 0;
        });
        var driver = new StreamConnection(
            stoppedHub,
            new SuppliedStream([]),
            options: MonitorSetup.Options
        );
        driver.Start();
        var closer = new Thread(isAborted ? driver.Abort : driver.Dispose);
        var events = new List<string>();
        driver.Transport.OnShutdown += () => events.Add("shutdown");
        onClock = () =>
        {
            closer.Start();
            Assert.True(
                SpinWait.SpinUntil(
                    () => closer.ThreadState.HasFlag(ThreadState.WaitSleepJoin),
                    WaitLimit
                )
            );
            var stop = stoppedHub.StopAsync(() => events.Add("final"));
            Assert.True(stop.IsCompletedSuccessfully);
        };

        stoppedHub.RunReadyWork();

        Assert.True(closer.Join(WaitLimit));
        Assert.Equal(["final", "shutdown"], events);
        AssertEnd(driver, null);
    }

    [Fact]
    public async Task should_pass_on_the_failure_of_one_subscriber()
    {
        var hub = new Hub();
        var failure = new ApplicationException("shutdown");
        var driver = CreateDriver(hub, new SuppliedStream([]));
        driver.Start();
        driver.Transport.OnShutdown += () => throw failure;

        var error = await Assert.ThrowsAsync<ApplicationException>(() => hub.StopAsync(() => { }));

        Assert.Same(failure, error);
        AssertEnd(driver, null);
    }

    [Fact]
    public async Task should_publish_the_final_sample_of_a_dedicated_hub()
    {
        var hub = new Hub();
        hub.Start();
        var creation = new TaskCompletionSource<StreamConnection>();
        hub.Post(() =>
        {
            var created = CreateDriver(hub, new SuppliedStream([]));
            created.Start();
            creation.SetResult(created);
        });
        var driver = await creation.Task.WaitAsync(
            WaitLimit,
            TestContext.Current.CancellationToken
        );

        await hub.StopAsync(driver.Dispose)
            .WaitAsync(WaitLimit, TestContext.Current.CancellationToken);

        AssertEnd(driver, null);
    }

    [Theory]
    [InlineData(false)]
    [InlineData(true)]
    public void should_release_an_ended_driver(bool isStopped)
    {
        var hub = new Hub();
        var reference = CreateEndedDriver(hub, isStopped);

        Assert.True(
            SpinWait.SpinUntil(
                () =>
                {
                    GC.Collect();
                    GC.WaitForPendingFinalizers();
                    return !reference.IsAlive;
                },
                WaitLimit
            )
        );
        GC.KeepAlive(hub);
    }
}
